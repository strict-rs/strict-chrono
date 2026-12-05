// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! A collection of parsed date and time items.
//! They can be constructed incrementally while being checked for consistency.

use core::num::TryFromIntError;
use core::ops::RangeInclusive;

use super::IMPOSSIBLE;
use super::NOT_ENOUGH;
use super::OUT_OF_RANGE;
use super::ParseResult;
use super::ZonedParseError;
use crate::DateTime;
use crate::Datelike as _;
use crate::TimeDelta;
use crate::Timelike as _;
use crate::Weekday;
use crate::naive::NaiveDate;
use crate::naive::NaiveDateTime;
use crate::naive::NaiveTime;
use crate::offset::FixedOffset;
use crate::offset::MappedLocalTime;
use crate::offset::Offset as _;
use crate::offset::TimeZone;

/// A type to hold parsed fields of date and time that can check all fields are consistent.
///
/// There are three classes of methods:
///
/// - `set_*` methods to set fields you have available. They do a basic range check, and if the same
///   field is set more than once it is checked for consistency.
///
/// - `to_*` methods try to make a concrete date and time value out of set fields. They fully check
///   that all fields are consistent and whether the date/datetime exists.
///
/// - Methods to inspect the parsed fields.
///
/// `Parsed` is used internally by all parsing functions in chrono. It is a public type so that it
/// can be used to write custom parsers that reuse the resolving algorithm, or to inspect the
/// results of a string parsed with chrono without converting it to concrete types.
///
/// # Resolving algorithm
///
/// Resolving date/time parts is littered with lots of corner cases, which is why common date/time
/// parsers do not implement it correctly.
///
/// Chrono provides a complete resolution algorithm that checks all fields for consistency via the
/// `Parsed` type.
///
/// As an easy example, consider RFC 2822. The [RFC 2822 date and time format] has a day of the week
/// part, which should be consistent with the other date parts. But a `strptime`-based parse would
/// happily accept inconsistent input:
///
/// ```python
/// >>> import time
/// >>> time.strptime('Wed, 31 Dec 2014 04:26:40 +0000',
///                   '%a, %d %b %Y %H:%M:%S +0000')
/// time.struct_time(tm_year=2014, tm_mon=12, tm_mday=31,
///                  tm_hour=4, tm_min=26, tm_sec=40,
///                  tm_wday=2, tm_yday=365, tm_isdst=-1)
/// >>> time.strptime('Thu, 31 Dec 2014 04:26:40 +0000',
///                   '%a, %d %b %Y %H:%M:%S +0000')
/// time.struct_time(tm_year=2014, tm_mon=12, tm_mday=31,
///                  tm_hour=4, tm_min=26, tm_sec=40,
///                  tm_wday=3, tm_yday=365, tm_isdst=-1)
/// ```
///
/// [RFC 2822 date and time format]: https://tools.ietf.org/html/rfc2822#section-3.3
///
/// # Example
///
/// Let's see how `Parsed` correctly detects the second RFC 2822 string from before is inconsistent.
///
/// ```
/// # #[cfg(feature = "alloc")]
/// # fn main() -> impl std::process::Termination {
/// use chrono::ParseError;
/// use chrono::Weekday;
/// use chrono::format::ParseErrorKind;
/// use chrono::format::Parsed;
///
/// let readings = (|| {
///   let mut parsed = Parsed::new();
///   parsed.set_day(31)?;
///   parsed.set_month(12)?;
///   parsed.set_year(2014)?;
///   parsed.set_hour(4)?;
///   parsed.set_minute(26)?;
///   parsed.set_second(40)?;
///   parsed.set_offset(0)?;
///
///   let mut consistent = parsed;
///   consistent.set_weekday(Weekday::Wed)?;
///   let rendered = consistent.resolve_datetime()?.to_rfc2822();
///   parsed.set_weekday(Weekday::Thu)?;
///   Ok::<_, ParseError>((rendered, parsed.resolve_datetime()))
/// })();
/// strict_test_support::ensure_that(
///   readings,
///   "the weekday must match the calendar date",
///   |result| {
///     result.as_ref().is_ok_and(|(rendered, invalid)| {
///       rendered.as_deref() == Ok("Wed, 31 Dec 2014 04:26:40 +0000")
///         && invalid.as_ref().is_err_and(|error| error.kind() == ParseErrorKind::Impossible)
///     })
///   },
/// )
/// .map(drop)
/// # }
/// # #[cfg(not(feature = "alloc"))]
/// # fn main() {}
/// ```
///
/// The same using chrono's built-in parser for RFC 2822 (the [RFC2822 formatting item]) and
/// [`format::parse()`] showing how to inspect a field on failure.
///
/// [RFC2822 formatting item]: crate::format::Fixed::RFC2822
/// [`format::parse()`]: crate::format::parse()
///
/// ```
/// # #[cfg(feature = "alloc")]
/// # fn main() -> impl std::process::Termination {
/// use chrono::ParseError;
/// use chrono::Weekday;
/// use chrono::format::Fixed;
/// use chrono::format::Item;
/// use chrono::format::ParseErrorKind;
/// use chrono::format::Parsed;
/// use chrono::format::parse;
///
/// let rfc_2822 = [Item::Fixed(Fixed::RFC2822)];
/// let parse_fields = |text| {
///   let mut parsed = Parsed::new();
///   parse(&mut parsed, text, rfc_2822.iter())?;
///   Ok::<_, ParseError>(parsed)
/// };
/// let valid_text = "Wed, 31 Dec 2014 04:26:40 +0000";
/// let rendered = parse_fields(valid_text)
///   .and_then(|fields| fields.resolve_datetime())
///   .map(|instant| instant.to_rfc2822());
/// let rejected = parse_fields("Thu, 31 Dec 2014 04:26:40 +0000")
///   .map(|fields| (fields.weekday(), fields.resolve_datetime()));
/// strict_test_support::ensure_that(
///   (rendered, rejected),
///   "parsing preserves the weekday field when resolution fails",
///   |(rendered, rejected)| {
///     rendered.as_ref().is_ok_and(|text| text.as_deref() == Ok(valid_text))
///       && rejected.as_ref().is_ok_and(|(day, result)| {
///         day == &Some(Weekday::Thu)
///           && result.as_ref().is_err_and(|error| error.kind() == ParseErrorKind::Impossible)
///       })
///   },
/// )
/// .map(drop)
/// # }
/// # #[cfg(not(feature = "alloc"))]
/// # fn main() {}
/// ```
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Parsed {
  #[doc(hidden)]
  pub year:            Option<i32>,
  #[doc(hidden)]
  pub year_div_100:    Option<i32>,
  #[doc(hidden)]
  pub year_mod_100:    Option<i32>,
  #[doc(hidden)]
  pub isoyear:         Option<i32>,
  #[doc(hidden)]
  pub isoyear_div_100: Option<i32>,
  #[doc(hidden)]
  pub isoyear_mod_100: Option<i32>,
  #[doc(hidden)]
  pub quarter:         Option<u32>,
  #[doc(hidden)]
  pub month:           Option<u32>,
  #[doc(hidden)]
  pub week_from_sun:   Option<u32>,
  #[doc(hidden)]
  pub week_from_mon:   Option<u32>,
  #[doc(hidden)]
  pub isoweek:         Option<u32>,
  #[doc(hidden)]
  pub weekday:         Option<Weekday>,
  #[doc(hidden)]
  pub ordinal:         Option<u32>,
  #[doc(hidden)]
  pub day:             Option<u32>,
  #[doc(hidden)]
  pub hour_div_12:     Option<u32>,
  #[doc(hidden)]
  pub hour_mod_12:     Option<u32>,
  #[doc(hidden)]
  pub minute:          Option<u32>,
  #[doc(hidden)]
  pub second:          Option<u32>,
  #[doc(hidden)]
  pub nanosecond:      Option<u32>,
  #[doc(hidden)]
  pub timestamp:       Option<i64>,
  #[doc(hidden)]
  pub offset:          Option<i32>,
}

#[cfg(feature = "defmt")]
crate::defmt_fields!(
  Parsed,
  "Parsed {{ year: {:?}, year_div_100: {:?}, year_mod_100: {:?}, isoyear: {:?}, isoyear_div_100: {:?}, isoyear_mod_100: {:?}, quarter: \
   {:?}, month: {:?}, week_from_sun: {:?}, week_from_mon: {:?}, isoweek: {:?}, weekday: {:?}, ordinal: {:?}, day: {:?}, hour_div_12: \
   {:?}, hour_mod_12: {:?}, minute: {:?}, second: {:?}, nanosecond: {:?}, timestamp: {:?}, offset: {:?} }}",
  year,
  year_div_100,
  year_mod_100,
  isoyear,
  isoyear_div_100,
  isoyear_mod_100,
  quarter,
  month,
  week_from_sun,
  week_from_mon,
  isoweek,
  weekday,
  ordinal,
  day,
  hour_div_12,
  hour_mod_12,
  minute,
  second,
  nanosecond,
  timestamp,
  offset,
);

/// Parser operation that records one integer calendar component.
pub(super) type NumericSetter = fn(&mut Parsed, i64) -> ParseResult<()>;

/// Checks if `old` is either empty or has the same value as `new` (i.e. "consistent"),
/// and if it is empty, set `old` to `new` as well.
#[inline]
fn set_if_consistent<Field: PartialEq>(slot: &mut Option<Field>, incoming: Field) -> ParseResult<()> {
  if slot.as_ref().is_some_and(|stored| *stored != incoming) {
    return Err(IMPOSSIBLE);
  }
  *slot = Some(incoming);
  Ok(())
}

/// Check both the calendar component's valid range and the storage integer's range.
fn bounded<Field: TryFrom<i64, Error = TryFromIntError>>(input: i64, bounds: RangeInclusive<i64>) -> ParseResult<Field> {
  if !bounds.contains(&input) {
    return Err(OUT_OF_RANGE);
  }
  Field::try_from(input).map_err(super::ParseError::from)
}

/// Record a numeric component only after validating its value and checking any earlier reading.
fn set_bounded<Field: TryFrom<i64, Error = TryFromIntError> + PartialEq>(
  slot: &mut Option<Field>,
  input: i64,
  bounds: RangeInclusive<i64>,
) -> ParseResult<()> {
  set_if_consistent(slot, bounded(input, bounds)?)
}

/// Check supplied century components against a complete year. Component-only notation is unsigned.
fn year_parts_match(year: i32, century: Option<i32>, within_century: Option<i32>) -> bool {
  if year.is_negative() {
    return century.is_none() && within_century.is_none();
  }
  century.is_none_or(|given| given == year.div_euclid(100)) && within_century.is_none_or(|given| given == year.rem_euclid(100))
}

/// Resolve a Gregorian or ISO year before selecting a calendar representation.
fn resolve_year(full: Option<i32>, century: Option<i32>, within_century: Option<i32>) -> ParseResult<Option<i32>> {
  match (full, century, within_century) {
    // A supplied full year without century fields needs no decomposition, including BCE years.
    (year, None, None) => Ok(year),
    (Some(year), hundreds, low @ (Some(0..=99) | None)) => year_parts_match(year, hundreds, low).then_some(Some(year)).ok_or(IMPOSSIBLE),
    (None, Some(hundreds), Some(low @ 0..=99)) => {
      if hundreds.is_negative() {
        return Err(IMPOSSIBLE);
      }
      hundreds
        .checked_mul(100)
        .and_then(|base| base.checked_add(low))
        .map(Some)
        .ok_or(OUT_OF_RANGE)
    }
    // Preserve strptime's two-digit window: 00–69 denote 2000–2069 and 70–99 denote 1970–1999.
    (None, None, Some(low @ 0..=99)) => Ok(Some(low.saturating_add(if low < 70 { 2000 } else { 1900 }))),
    (None, Some(_), None) => Err(NOT_ENOUGH),
    (_, _, Some(_)) => Err(OUT_OF_RANGE),
  }
}

impl Default for Parsed {
  fn default() -> Self {
    Self::new()
  }
}

impl Parsed {
  /// Returns the initial value of parsed parts.
  #[must_use]
  pub const fn new() -> Self {
    Self {
      year:            None,
      year_div_100:    None,
      year_mod_100:    None,
      isoyear:         None,
      isoyear_div_100: None,
      isoyear_mod_100: None,
      quarter:         None,
      month:           None,
      week_from_sun:   None,
      week_from_mon:   None,
      isoweek:         None,
      weekday:         None,
      ordinal:         None,
      day:             None,
      hour_div_12:     None,
      hour_mod_12:     None,
      minute:          None,
      second:          None,
      nanosecond:      None,
      timestamp:       None,
      offset:          None,
    }
  }

  /// Set the [`year`](Parsed::year) field to the given value.
  ///
  /// The value can be negative, unlike the [`year_div_100`](Parsed::year_div_100) and
  /// [`year_mod_100`](Parsed::year_mod_100) fields.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is outside the range of an `i32`.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "keeps signed year validation distinct from the nonnegative century and two-digit year fields"
  )]
  pub fn set_year(&mut self, year: i64) -> ParseResult<()> {
    set_if_consistent(&mut self.year, i32::try_from(year)?)
  }

  /// Set the [`year_div_100`](Parsed::year_div_100) field to the given value.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is negative or if it is greater than `i32::MAX`.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes validated century input for custom calendar-date parsers"
  )]
  pub fn set_year_div_100(&mut self, century: i64) -> ParseResult<()> {
    set_bounded(&mut self.year_div_100, century, 0..=i64::from(i32::MAX))
  }

  /// Set the [`year_mod_100`](Parsed::year_mod_100) field to the given value.
  ///
  /// When set it implies that the year is not negative.
  ///
  /// If this field is set while the [`year_div_100`](Parsed::year_div_100) field is missing (and
  /// the full [`year`](Parsed::year) field is also not set), it assumes a default value for the
  /// [`year_div_100`](Parsed::year_div_100) field.
  /// The default is 19 when `year_mod_100 >= 70` and 20 otherwise.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is negative or if it is greater than 99.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes the two-digit calendar year separately from the century inference during resolution"
  )]
  pub fn set_year_mod_100(&mut self, year_in_century: i64) -> ParseResult<()> {
    set_bounded(&mut self.year_mod_100, year_in_century, 0..=99)
  }

  /// Set the [`isoyear`](Parsed::isoyear) field, that is part of an [ISO 8601 week date], to the
  /// given value.
  ///
  /// The value can be negative, unlike the [`isoyear_div_100`](Parsed::isoyear_div_100) and
  /// [`isoyear_mod_100`](Parsed::isoyear_mod_100) fields.
  ///
  /// [ISO 8601 week date]: crate::NaiveDate#week-date
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is outside the range of an `i32`.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "keeps signed ISO week year input distinct from the Gregorian calendar year"
  )]
  pub fn set_isoyear(&mut self, year: i64) -> ParseResult<()> {
    set_if_consistent(&mut self.isoyear, i32::try_from(year)?)
  }

  /// Set the century of the [ISO 8601 week-numbering year](crate::NaiveDate#week-date).
  ///
  /// This field combines with [`Parsed::isoyear_mod_100`] to resolve the ISO year. The ISO year
  /// can differ from the Gregorian year near New Year's Day, so [`Self::set_year_div_100`]
  /// sets the Gregorian century separately.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` for a negative century or a century greater than `i32::MAX`.
  ///
  /// Returns `IMPOSSIBLE` if a different ISO century was already recorded.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes the ISO week-year century as a separate validated input"
  )]
  pub fn set_isoyear_div_100(&mut self, century: i64) -> ParseResult<()> {
    set_bounded(&mut self.isoyear_div_100, century, 0..=i64::from(i32::MAX))
  }

  /// Set the [`isoyear_mod_100`](Parsed::isoyear_mod_100) field, that is part of an
  /// [ISO 8601 week date], to the given value.
  ///
  /// When set it implies that the year is not negative.
  ///
  /// If this field is set while the [`isoyear_div_100`](Parsed::isoyear_div_100) field is missing
  /// (and the full [`isoyear`](Parsed::isoyear) field is also not set), it assumes a default
  /// value for the [`isoyear_div_100`](Parsed::isoyear_div_100) field.
  /// The default is 19 when `year_mod_100 >= 70` and 20 otherwise.
  ///
  /// [ISO 8601 week date]: crate::NaiveDate#week-date
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is negative or if it is greater than 99.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes the two-digit ISO week year without conflating it with the Gregorian year"
  )]
  pub fn set_isoyear_mod_100(&mut self, year_in_century: i64) -> ParseResult<()> {
    set_bounded(&mut self.isoyear_mod_100, year_in_century, 0..=99)
  }

  /// Set the [`quarter`](Parsed::quarter) field to the given value.
  ///
  /// Quarter 1 starts in January.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 1-4.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "provides a public quarter consistency constraint independently of month inference"
  )]
  pub fn set_quarter(&mut self, quarter: i64) -> ParseResult<()> {
    set_bounded(&mut self.quarter, quarter, 1..=4)
  }

  /// Set the [`month`](Parsed::month) field to the given value.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 1-12.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "centralizes month bounds and conflicting repeated fields for numeric and named-month parsers"
  )]
  pub fn set_month(&mut self, month: i64) -> ParseResult<()> {
    set_bounded(&mut self.month, month, 1..=12)
  }

  /// Set the [`week_from_sun`](Parsed::week_from_sun) week number field to the given value.
  ///
  /// Week 1 starts at the first Sunday of January.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 0-53.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "preserves Sunday-based week numbering including week zero for custom input formats"
  )]
  pub fn set_week_from_sun(&mut self, week: i64) -> ParseResult<()> {
    set_bounded(&mut self.week_from_sun, week, 0..=53)
  }

  /// Set the [`week_from_mon`](Parsed::week_from_mon) week number field to the given value.
  /// Set the 'week number starting with Monday' field to the given value.
  ///
  /// Week 1 starts at the first Monday of January.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 0-53.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "preserves Monday-based week numbering including week zero, distinct from ISO weeks"
  )]
  pub fn set_week_from_mon(&mut self, week: i64) -> ParseResult<()> {
    set_bounded(&mut self.week_from_mon, week, 0..=53)
  }

  /// Set the [`isoweek`](Parsed::isoweek) field for an [ISO 8601 week date] to the given value.
  ///
  /// [ISO 8601 week date]: crate::NaiveDate#week-date
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 1-53.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "validates the ISO week field before resolving it with its year and weekday"
  )]
  pub fn set_isoweek(&mut self, week: i64) -> ParseResult<()> {
    set_bounded(&mut self.isoweek, week, 1..=53)
  }

  /// Set the [`weekday`](Parsed::weekday) field to the given value.
  ///
  /// # Errors
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  pub fn set_weekday(&mut self, weekday: Weekday) -> ParseResult<()> {
    set_if_consistent(&mut self.weekday, weekday)
  }

  /// Set the [`ordinal`](Parsed::ordinal) (day of the year) field to the given value.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 1-366.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "validates the year-independent ordinal range before resolution knows whether the year is leap"
  )]
  pub fn set_ordinal(&mut self, ordinal: i64) -> ParseResult<()> {
    set_bounded(&mut self.ordinal, ordinal, 1..=366)
  }

  /// Set the [`day`](Parsed::day) of the month field to the given value.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 1-31.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "lets callers accumulate a day of month before its month and year are known"
  )]
  pub fn set_day(&mut self, month_day: i64) -> ParseResult<()> {
    set_bounded(&mut self.day, month_day, 1..=31)
  }

  /// Set the [`hour_div_12`](Parsed::hour_div_12) am/pm field to the given value.
  ///
  /// `false` indicates AM and `true` indicates PM.
  ///
  /// # Errors
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  pub fn set_ampm(&mut self, afternoon: bool) -> ParseResult<()> {
    set_if_consistent(&mut self.hour_div_12, u32::from(afternoon))
  }

  /// Set the [`hour_mod_12`](Parsed::hour_mod_12) field, for the hour number in 12-hour clocks,
  /// to the given value.
  ///
  /// Value must be in the canonical range of 1-12.
  /// It will internally be stored as 0-11 (`value % 12`).
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 1-12.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "normalizes 12 to zero within the half-day while preserving separate AM or PM input"
  )]
  pub fn set_hour12(&mut self, hour: i64) -> ParseResult<()> {
    let clock_hour: u32 = bounded(hour, 1..=12)?;
    set_if_consistent(&mut self.hour_mod_12, clock_hour.rem_euclid(12))
  }

  /// Set the [`hour_div_12`](Parsed::hour_div_12) and [`hour_mod_12`](Parsed::hour_mod_12)
  /// fields to the given value for a 24-hour clock.
  ///
  /// # Errors
  ///
  /// May return `OUT_OF_RANGE` if `value` is not in the range 0-23.
  /// Currently only checks the value is not out of range for a `u32`.
  ///
  /// Returns `IMPOSSIBLE` one of the fields was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "validates and updates both half-day fields together, preserving the parsed state on conflict"
  )]
  pub fn set_hour(&mut self, hour: i64) -> ParseResult<()> {
    let clock_hour: u32 = bounded(hour, 0..=23)?;
    let mut meridiem = self.hour_div_12;
    set_if_consistent(&mut meridiem, clock_hour.div_euclid(12))?;
    set_if_consistent(&mut self.hour_mod_12, clock_hour.rem_euclid(12))?;
    self.hour_div_12 = meridiem;
    Ok(())
  }

  /// Set the [`minute`](Parsed::minute) field to the given value.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 0-59.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "provides a checked minute input for custom parsers accumulating partial times"
  )]
  pub fn set_minute(&mut self, minute: i64) -> ParseResult<()> {
    set_bounded(&mut self.minute, minute, 0..=59)
  }

  /// Set the [`second`](Parsed::second) field to the given value.
  ///
  /// The value can be 60 in the case of a leap second.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 0-60.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "centralizes the leap-second exception while rejecting conflicting second inputs"
  )]
  pub fn set_second(&mut self, second: i64) -> ParseResult<()> {
    set_bounded(&mut self.second, second, 0..=60)
  }

  /// Set the [`nanosecond`](Parsed::nanosecond) field to the given value.
  ///
  /// This is the number of nanoseconds since the whole second.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is not in the range 0-999,999,999.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "shares a consistency check across numeric and fixed or variable fractional-second directives"
  )]
  pub fn set_nanosecond(&mut self, nanosecond: i64) -> ParseResult<()> {
    set_bounded(&mut self.nanosecond, nanosecond, 0..=999_999_999)
  }

  /// Set the [`timestamp`](Parsed::timestamp) field to the given value.
  ///
  /// A Unix timestamp is defined as the number of non-leap seconds since midnight UTC on
  /// January 1, 1970.
  ///
  /// # Errors
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "lets external format parsers supply Unix seconds for consistency checks against civil fields"
  )]
  pub fn set_timestamp(&mut self, seconds: i64) -> ParseResult<()> {
    set_if_consistent(&mut self.timestamp, seconds)
  }

  /// Set the [`offset`](Parsed::offset) field to the given value.
  ///
  /// The offset is in seconds from local time to UTC.
  ///
  /// # Errors
  ///
  /// Returns `OUT_OF_RANGE` if `value` is outside the range of an `i32`.
  ///
  /// Returns `IMPOSSIBLE` if this field was already set to a different value.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "centralizes offset-width and consistency checks across the supported offset grammars"
  )]
  pub fn set_offset(&mut self, seconds: i64) -> ParseResult<()> {
    set_if_consistent(&mut self.offset, i32::try_from(seconds)?)
  }

  /// Returns a parsed naive date out of given fields.
  ///
  /// This method is able to determine the date from given subset of fields:
  ///
  /// - Year, month, day.
  /// - Year, day of the year (ordinal).
  /// - Year, week number counted from Sunday or Monday, day of the week.
  /// - ISO week date.
  ///
  /// Gregorian year and ISO week date year can have their century number (`*_div_100`) omitted,
  /// the two-digit year is used to guess the century number then.
  ///
  /// It checks all given date fields are consistent with each other.
  ///
  /// # Errors
  ///
  /// This method returns:
  /// - `IMPOSSIBLE` if any of the date fields conflict.
  /// - `NOT_ENOUGH` if there are not enough fields set in `Parsed` for a complete date.
  /// - `OUT_OF_RANGE`
  ///   - if any of the date fields of `Parsed` are set to a value beyond their acceptable range.
  ///   - if the value would be outside the range of a [`NaiveDate`].
  ///   - if the date does not exist.
  pub fn resolve_naive_date(&self) -> ParseResult<NaiveDate> {
    let calendar_year = resolve_year(self.year, self.year_div_100, self.year_mod_100)?;
    let iso_year = resolve_year(self.isoyear, self.isoyear_div_100, self.isoyear_mod_100)?;
    // Construct one candidate from the first complete coordinate system. Fields from other
    // systems are still checked below, so a valid Y-M-D does not override an inconsistent
    // weekday, ordinal, or ISO week.
    let candidate = match (calendar_year, iso_year, self) {
      (
        Some(year),
        _,
        &Self {
          month: Some(month),
          day: Some(day),
          ..
        },
      ) => NaiveDate::from_ymd_opt(year, month, day).ok_or(OUT_OF_RANGE)?,
      (
        Some(year),
        _,
        &Self {
          ordinal: Some(ordinal), ..
        },
      ) => NaiveDate::from_yo_opt(year, ordinal).ok_or(OUT_OF_RANGE)?,
      (
        Some(year),
        _,
        &Self {
          week_from_sun: Some(week),
          weekday: Some(weekday),
          ..
        },
      ) => resolve_week_date(year, week, weekday, Weekday::Sun)?,
      (
        Some(year),
        _,
        &Self {
          week_from_mon: Some(week),
          weekday: Some(weekday),
          ..
        },
      ) => resolve_week_date(year, week, weekday, Weekday::Mon)?,
      (
        _,
        Some(year),
        &Self {
          isoweek: Some(week),
          weekday: Some(weekday),
          ..
        },
      ) => NaiveDate::from_isoywd_opt(year, week, weekday).ok_or(OUT_OF_RANGE)?,
      _ => return Err(NOT_ENOUGH),
    };

    let iso_week = candidate.iso_week();
    let consistent = self.year.is_none_or(|year| year == candidate.year())
      && year_parts_match(candidate.year(), self.year_div_100, self.year_mod_100)
      && self.isoyear.is_none_or(|year| year == iso_week.year())
      && year_parts_match(iso_week.year(), self.isoyear_div_100, self.isoyear_mod_100)
      && self.isoweek.is_none_or(|week| week == iso_week.week())
      && self.month.is_none_or(|month| month == candidate.month())
      && self.day.is_none_or(|month_day| month_day == candidate.day())
      && self.quarter.is_none_or(|quarter| quarter == candidate.quarter())
      && self.weekday.is_none_or(|weekday| weekday == candidate.weekday())
      && self.ordinal.is_none_or(|ordinal| ordinal == candidate.ordinal())
      && self
        .week_from_sun
        .is_none_or(|week| i64::from(week) == i64::from(candidate.weeks_from(Weekday::Sun)))
      && self
        .week_from_mon
        .is_none_or(|week| i64::from(week) == i64::from(candidate.weeks_from(Weekday::Mon)));
    consistent.then_some(candidate).ok_or(IMPOSSIBLE)
  }

  /// Returns a parsed naive time out of given fields.
  ///
  /// This method is able to determine the time from given subset of fields:
  ///
  /// - Hour, minute. (second and nanosecond assumed to be 0)
  /// - Hour, minute, second. (nanosecond assumed to be 0)
  /// - Hour, minute, second, nanosecond.
  ///
  /// It is able to handle leap seconds when given second is 60.
  ///
  /// # Errors
  ///
  /// This method returns:
  /// - `OUT_OF_RANGE` if any of the time fields of `Parsed` are set to a value beyond their
  ///   acceptable range.
  /// - `NOT_ENOUGH` if an hour field is missing, if AM/PM is missing in a 12-hour clock, if minutes
  ///   are missing, or if seconds are missing while the nanosecond field is present.
  pub fn resolve_naive_time(&self) -> ParseResult<NaiveTime> {
    let required = |field: Option<u32>, maximum| {
      let component = field.ok_or(NOT_ENOUGH)?;
      (component <= maximum).then_some(component).ok_or(OUT_OF_RANGE)
    };
    let half_day = required(self.hour_div_12, 1)?;
    let hour = half_day.saturating_mul(12).saturating_add(required(self.hour_mod_12, 11)?);
    let minute = required(self.minute, 59)?;
    let (second, extra_nanos) = match self.second.unwrap_or(0) {
      clock_second @ 0..=59 => (clock_second, 0_u32),
      60 => (59, 1_000_000_000),
      _ => return Err(OUT_OF_RANGE),
    };
    let fraction = match self.nanosecond {
      Some(nanos @ 0..=999_999_999) if self.second.is_some() => nanos,
      Some(0..=999_999_999) => return Err(NOT_ENOUGH), // second is missing
      Some(_) => return Err(OUT_OF_RANGE),
      None => 0,
    };
    NaiveTime::from_hms_nano_opt(hour, minute, second, extra_nanos.saturating_add(fraction)).ok_or(OUT_OF_RANGE)
  }

  /// Returns a parsed naive date and time out of given fields, except for the offset field.
  ///
  /// The offset is assumed to have a given value. It is not compared against the offset field set
  /// in the `Parsed` type, so it is allowed to be inconsistent.
  ///
  /// This method is able to determine the combined date and time from date and time fields or
  /// from a single timestamp field. It checks all fields are consistent with each other.
  ///
  /// # Errors
  ///
  /// This method returns:
  /// - `IMPOSSIBLE`  if any of the date fields conflict, or if a timestamp conflicts with any of
  ///   the other fields.
  /// - `NOT_ENOUGH` if there are not enough fields set in `Parsed` for a complete datetime.
  /// - `OUT_OF_RANGE`
  ///   - if any of the date or time fields of `Parsed` are set to a value beyond their acceptable
  ///     range.
  ///   - if the value would be outside the range of a [`NaiveDateTime`].
  ///   - if the date does not exist.
  pub fn resolve_naive_datetime_with_offset(&self, offset: i32) -> ParseResult<NaiveDateTime> {
    match (self.resolve_naive_date(), self.resolve_naive_time(), self.timestamp) {
      (Ok(day), Ok(clock), _) => {
        let wall = day.and_time(clock);
        let seconds = wall.and_utc().timestamp().checked_sub(i64::from(offset)).ok_or(OUT_OF_RANGE)?;
        self
          .matches_timestamp(seconds, clock.nanosecond())
          .then_some(wall)
          .ok_or(IMPOSSIBLE)
      }
      (Err(OUT_OF_RANGE), _, Some(_)) | (_, Err(OUT_OF_RANGE), Some(_)) => Err(OUT_OF_RANGE),
      (Err(IMPOSSIBLE), _, Some(_)) | (_, Err(IMPOSSIBLE), Some(_)) => Err(IMPOSSIBLE),
      // The timestamp can supply missing fields. It cannot repair fields already known to
      // be out of range or inconsistent.
      (_, _, Some(stamp)) => self.complete_from_timestamp(stamp, offset),
      (Err(failure), _, None) | (_, Err(failure), None) => Err(failure),
    }
  }

  /// A Unix timestamp may name a leap second using either of its adjacent non-leap second counts.
  fn matches_timestamp(&self, seconds: i64, nanosecond: u32) -> bool {
    self
      .timestamp
      .is_none_or(|stamp| stamp == seconds || (nanosecond >= 1_000_000_000 && Some(stamp) == seconds.checked_add(1)))
  }

  /// Reconstruct missing fields from a Unix timestamp and check the fields already present.
  fn complete_from_timestamp(&self, stamp: i64, offset: i32) -> ParseResult<NaiveDateTime> {
    let seconds = stamp.checked_add(i64::from(offset)).ok_or(OUT_OF_RANGE)?;
    let instant = DateTime::from_timestamp_secs(seconds).ok_or(OUT_OF_RANGE)?.naive_utc();
    let mut fields = *self;
    // Unix seconds can identify a leap second by the count of second 59 or of the following
    // second 00. Use second 59 to fill the wall date and minute, keeping the explicit second 60.
    let wall = match (fields.second, instant.second()) {
      (Some(60), 59) => instant,
      (Some(60), 0) => instant
        .checked_sub_signed(TimeDelta::nanoseconds(1_000_000_000))
        .ok_or(OUT_OF_RANGE)?,
      (Some(60), _) => return Err(IMPOSSIBLE),
      (_, second) => {
        fields.set_second(i64::from(second))?;
        instant
      }
    };
    fields.set_year(i64::from(wall.year()))?;
    fields.set_ordinal(i64::from(wall.ordinal()))?;
    fields.set_hour(i64::from(wall.hour()))?;
    fields.set_minute(i64::from(wall.minute()))?;
    Ok(fields.resolve_naive_date()?.and_time(fields.resolve_naive_time()?))
  }

  /// Returns a parsed fixed time zone offset out of given fields.
  ///
  /// # Errors
  ///
  /// This method returns:
  /// - `OUT_OF_RANGE` if the offset is out of range for a `FixedOffset`.
  /// - `NOT_ENOUGH` if the offset field is not set.
  pub fn resolve_fixed_offset(&self) -> ParseResult<FixedOffset> {
    FixedOffset::east_opt(self.offset.ok_or(NOT_ENOUGH)?).ok_or(OUT_OF_RANGE)
  }

  /// Returns a parsed timezone-aware date and time out of given fields.
  ///
  /// This method is able to determine the combined date and time from date, time and offset
  /// fields, and/or from a single timestamp field. It checks all fields are consistent with each
  /// other.
  ///
  /// # Errors
  ///
  /// This method returns:
  /// - `IMPOSSIBLE`  if any of the date fields conflict, or if a timestamp conflicts with any of
  ///   the other fields.
  /// - `NOT_ENOUGH` if there are not enough fields set in `Parsed` for a complete datetime
  ///   including offset from UTC.
  /// - `OUT_OF_RANGE`
  ///   - if any of the fields of `Parsed` are set to a value beyond their acceptable range.
  ///   - if the value would be outside the range of a [`NaiveDateTime`] or [`FixedOffset`].
  ///   - if the date does not exist.
  pub fn resolve_datetime(&self) -> ParseResult<DateTime<FixedOffset>> {
    // If there is no explicit offset, consider a timestamp value as indication of a UTC value.
    let displacement = match (self.offset, self.timestamp) {
      (Some(off), _) => off,
      (None, Some(_)) => 0, // UNIX timestamp may assume 0 offset
      (None, None) => return Err(NOT_ENOUGH),
    };
    let datetime = self.resolve_naive_datetime_with_offset(displacement)?;
    let offset = FixedOffset::east_opt(displacement).ok_or(OUT_OF_RANGE)?;

    match offset.resolve_local_datetime(datetime) {
      MappedLocalTime::None => Err(IMPOSSIBLE),
      MappedLocalTime::Single(instant) => Ok(instant),
      MappedLocalTime::Ambiguous(..) => Err(NOT_ENOUGH),
    }
  }

  /// Returns a parsed timezone-aware date and time out of given fields,
  /// with an additional [`TimeZone`] used to interpret and validate the local date.
  ///
  /// This method is able to determine the combined date and time from date and time, and/or from
  /// a single timestamp field. It checks all fields are consistent with each other.
  ///
  /// If the parsed fields include an UTC offset, it also has to be consistent with the offset in
  /// the provided `tz` time zone for that datetime.
  ///
  /// # Errors
  ///
  /// This method returns:
  /// - `IMPOSSIBLE`
  ///   - if any of the date fields conflict, if a timestamp conflicts with any of the other fields,
  ///     or if the offset field is set but differs from the offset at that time in the `tz` time
  ///     zone.
  ///   - if the local datetime does not exists in the provided time zone (because it falls in a
  ///     transition due to for example DST).
  /// - `NOT_ENOUGH` if there are not enough fields set in `Parsed` for a complete datetime, or if
  ///   the local time in the provided time zone is ambiguous (because it falls in a transition due
  ///   to for example DST) while there is no offset field or timestamp field set.
  /// - `OUT_OF_RANGE`
  ///   - if the value would be outside the range of a [`NaiveDateTime`] or [`FixedOffset`].
  ///   - if any of the fields of `Parsed` are set to a value beyond their acceptable range.
  ///   - if the date does not exist.
  ///
  /// A failed UTC offset lookup returns [`ZonedParseError::Offset`] with the instant and the
  /// timezone's own error. Calendar errors are available in [`ZonedParseError::Fields`].
  pub fn resolve_datetime_with_timezone<Tz: TimeZone>(&self, tz: &Tz) -> Result<DateTime<Tz>, ZonedParseError<Tz::OffsetError>> {
    // A supplied timestamp is a UTC reading. Find its actual offset before reconstructing any
    // missing wall fields. Without a timestamp there is no UTC reading to look up.
    let timestamp_offset = self
      .timestamp
      .map(|seconds| {
        let utc = DateTime::from_timestamp(seconds, self.nanosecond.unwrap_or(0)).ok_or(OUT_OF_RANGE)?;
        tz.offset_from_utc_datetime(utc.naive_utc())
          .map(|offset| offset.fix().local_minus_utc())
          .map_err(|source| ZonedParseError::Offset {
            instant: utc,
            source,
          })
      })
      .transpose()?;
    let wall = self.resolve_naive_datetime_with_offset(timestamp_offset.unwrap_or(0))?;
    let matches_fields = |instant: &DateTime<Tz>| {
      self
        .offset
        .is_none_or(|specified| instant.offset().fix().local_minus_utc() == specified)
        && self.matches_timestamp(instant.timestamp(), instant.timestamp_subsec_nanos())
    };
    let resolved = match tz.resolve_local_datetime(wall) {
      MappedLocalTime::None => Err(IMPOSSIBLE),
      MappedLocalTime::Single(instant) => matches_fields(&instant).then_some(instant).ok_or(IMPOSSIBLE),
      // A parsed offset or timestamp can distinguish the two occurrences of a folded wall time.
      // If both still agree, the fields do not select a unique instant.
      MappedLocalTime::Ambiguous(early, late) => match (matches_fields(&early), matches_fields(&late)) {
        (true, false) => Ok(early),
        (false, true) => Ok(late),
        (false, false) => Err(IMPOSSIBLE),
        (true, true) => Err(NOT_ENOUGH),
      },
    };
    resolved.map_err(ZonedParseError::Fields)
  }

  #[must_use]
  /// Get the `year` field if set.
  ///
  /// See also [`set_year()`](Parsed::set_year).
  #[inline]
  pub const fn year(&self) -> Option<i32> {
    self.year
  }

  #[must_use]
  /// Get the `year_div_100` field if set.
  ///
  /// See also [`set_year_div_100()`](Parsed::set_year_div_100).
  #[inline]
  pub const fn year_div_100(&self) -> Option<i32> {
    self.year_div_100
  }

  #[must_use]
  /// Get the `year_mod_100` field if set.
  ///
  /// See also [`set_year_mod_100()`](Parsed::set_year_mod_100).
  #[inline]
  pub const fn year_mod_100(&self) -> Option<i32> {
    self.year_mod_100
  }

  #[must_use]
  /// Get the `isoyear` field that is part of an [ISO 8601 week date] if set.
  ///
  /// See also [`set_isoyear()`](Parsed::set_isoyear).
  ///
  /// [ISO 8601 week date]: crate::NaiveDate#week-date
  #[inline]
  pub const fn isoyear(&self) -> Option<i32> {
    self.isoyear
  }

  #[must_use]
  /// Get the `isoyear_div_100` field that is part of an [ISO 8601 week date] if set.
  ///
  /// See also [`set_isoyear_div_100()`](Parsed::set_isoyear_div_100).
  ///
  /// [ISO 8601 week date]: crate::NaiveDate#week-date
  #[inline]
  pub const fn isoyear_div_100(&self) -> Option<i32> {
    self.isoyear_div_100
  }

  #[must_use]
  /// Get the `isoyear_mod_100` field that is part of an [ISO 8601 week date] if set.
  ///
  /// See also [`set_isoyear_mod_100()`](Parsed::set_isoyear_mod_100).
  ///
  /// [ISO 8601 week date]: crate::NaiveDate#week-date
  #[inline]
  pub const fn isoyear_mod_100(&self) -> Option<i32> {
    self.isoyear_mod_100
  }

  #[must_use]
  /// Get the `quarter` field if set.
  ///
  /// See also [`set_quarter()`](Parsed::set_quarter).
  #[inline]
  pub const fn quarter(&self) -> Option<u32> {
    self.quarter
  }

  #[must_use]
  /// Get the `month` field if set.
  ///
  /// See also [`set_month()`](Parsed::set_month).
  #[inline]
  pub const fn month(&self) -> Option<u32> {
    self.month
  }

  #[must_use]
  /// Get the `week_from_sun` field if set.
  ///
  /// See also [`set_week_from_sun()`](Parsed::set_week_from_sun).
  #[inline]
  pub const fn week_from_sun(&self) -> Option<u32> {
    self.week_from_sun
  }

  #[must_use]
  /// Get the `week_from_mon` field if set.
  ///
  /// See also [`set_week_from_mon()`](Parsed::set_week_from_mon).
  #[inline]
  pub const fn week_from_mon(&self) -> Option<u32> {
    self.week_from_mon
  }

  #[must_use]
  /// Get the `isoweek` field that is part of an [ISO 8601 week date] if set.
  ///
  /// See also [`set_isoweek()`](Parsed::set_isoweek).
  ///
  /// [ISO 8601 week date]: crate::NaiveDate#week-date
  #[inline]
  pub const fn isoweek(&self) -> Option<u32> {
    self.isoweek
  }

  #[must_use]
  /// Get the `weekday` field if set.
  ///
  /// See also [`set_weekday()`](Parsed::set_weekday).
  #[inline]
  pub const fn weekday(&self) -> Option<Weekday> {
    self.weekday
  }

  #[must_use]
  /// Get the `ordinal` (day of the year) field if set.
  ///
  /// See also [`set_ordinal()`](Parsed::set_ordinal).
  #[inline]
  pub const fn ordinal(&self) -> Option<u32> {
    self.ordinal
  }

  #[must_use]
  /// Get the `day` of the month field if set.
  ///
  /// See also [`set_day()`](Parsed::set_day).
  #[inline]
  pub const fn day(&self) -> Option<u32> {
    self.day
  }

  #[must_use]
  /// Get the `hour_div_12` field (am/pm) if set.
  ///
  /// 0 indicates AM and 1 indicates PM.
  ///
  /// See also [`set_ampm()`](Parsed::set_ampm) and [`set_hour()`](Parsed::set_hour).
  #[inline]
  pub const fn hour_div_12(&self) -> Option<u32> {
    self.hour_div_12
  }

  #[must_use]
  /// Get the `hour_mod_12` field if set.
  ///
  /// See also [`set_hour12()`](Parsed::set_hour12) and [`set_hour()`](Parsed::set_hour).
  pub const fn hour_mod_12(&self) -> Option<u32> {
    self.hour_mod_12
  }

  #[must_use]
  /// Get the `minute` field if set.
  ///
  /// See also [`set_minute()`](Parsed::set_minute).
  #[inline]
  pub const fn minute(&self) -> Option<u32> {
    self.minute
  }

  #[must_use]
  /// Get the `second` field if set.
  ///
  /// See also [`set_second()`](Parsed::set_second).
  #[inline]
  pub const fn second(&self) -> Option<u32> {
    self.second
  }

  #[must_use]
  /// Get the `nanosecond` field if set.
  ///
  /// See also [`set_nanosecond()`](Parsed::set_nanosecond).
  #[inline]
  pub const fn nanosecond(&self) -> Option<u32> {
    self.nanosecond
  }

  #[must_use]
  /// Get the `timestamp` field if set.
  ///
  /// See also [`set_timestamp()`](Parsed::set_timestamp).
  #[inline]
  pub const fn timestamp(&self) -> Option<i64> {
    self.timestamp
  }

  #[must_use]
  /// Get the `offset` field if set.
  ///
  /// See also [`set_offset()`](Parsed::set_offset).
  #[inline]
  pub const fn offset(&self) -> Option<i32> {
    self.offset
  }
}

/// Create a `NaiveDate` when given a year, week, weekday, and the definition at which day of the
/// week a week starts.
///
/// Returns `IMPOSSIBLE` if `week` is `0` or `53` and the `weekday` falls outside the year.
fn resolve_week_date(year: i32, week: u32, weekday: Weekday, week_start_day: Weekday) -> ParseResult<NaiveDate> {
  if week > 53 {
    return Err(OUT_OF_RANGE);
  }

  let first_day_of_year = NaiveDate::from_yo_opt(year, 1).ok_or(OUT_OF_RANGE)?;
  // Ordinal of the day at which week 1 starts.
  let first_week_start = 1_u32.saturating_add(week_start_day.days_since(first_day_of_year.weekday()));
  // Number of the `weekday`, which is 0 for the first day of the week.
  let days_into_week = weekday.days_since(week_start_day);
  let ordinal = first_week_start
    .saturating_add(week.saturating_mul(7))
    .saturating_add(days_into_week)
    .checked_sub(7)
    .ok_or(IMPOSSIBLE)?;
  first_day_of_year.with_ordinal(ordinal).ok_or(IMPOSSIBLE)
}

#[cfg(test)]
mod tests {
  use core::convert::Infallible;

  use super::super::IMPOSSIBLE;
  use super::super::NOT_ENOUGH;
  use super::super::OUT_OF_RANGE;
  use super::Parsed;
  use crate::Datelike as _;
  use crate::DstTester;
  use crate::EpochRules;
  use crate::RulesUnavailable;
  use crate::Weekday::*;
  use crate::format::StrftimeItems;
  use crate::format::parse_and_remainder;
  use crate::naive::NaiveDate;
  use crate::naive::NaiveTime;
  use crate::offset::FixedOffset;
  use crate::offset::Utc;

  /// Parsed fields, the original suffix and the offset resolution outcomes at each stage.
  type PartialOffset = (
    Parsed,
    crate::ParseResult<&'static str>,
    crate::ParseResult<FixedOffset>,
    crate::ParseResult<FixedOffset>,
    crate::ParseResult<()>,
    crate::ParseResult<FixedOffset>,
  );

  #[test]
  fn resolves_the_offset_independently_of_the_civil_fields() -> crate::PredicateTest<PartialOffset> {
    let mut fields = Parsed::default();
    let suffix = parse_and_remainder(
      &mut fields,
      "2038-01-19 03:14 +23:59 payload",
      StrftimeItems::new("%Y-%m-%d %H:%M %:z"),
    );
    let valid = fields.resolve_fixed_offset();
    let mut offset_only = Parsed::default();
    let missing = offset_only.resolve_fixed_offset();
    let stored = offset_only.set_offset(86_400);
    let outside = offset_only.resolve_fixed_offset();
    strict_test_support::ensure_that(
      (fields, suffix, valid, missing, stored, outside),
      "prefix parsing preserves the suffix; offset resolution distinguishes absent, valid, and out-of-range fields",
      |&(parsed, remainder, resolved, absent, accepted, rejected)| {
        (parsed.year(), parsed.month(), parsed.day(), parsed.minute(), parsed.second()) == (Some(2038), Some(1), Some(19), Some(14), None)
          && parsed.offset() == Some(86_340)
          && remainder == Ok(" payload")
          && resolved.is_ok_and(|offset| offset.local_minus_utc() == 86_340)
          && absent == Err(NOT_ENOUGH)
          && accepted.is_ok()
          && rejected == Err(OUT_OF_RANGE)
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Result of parsing with a timezone whose UTC offset is always available.
  type CertainZone<Zone> = Result<crate::DateTime<Zone>, crate::ZonedParseError<Infallible>>;

  /// Parsed wall time and the complete result of resolving it through the seasonal rules.
  type FoldCase = (Parsed, CertainZone<DstTester>, crate::ParseResult<(i64, i32)>);

  #[test]
  fn timestamps_and_offsets_select_the_requested_occurrence_of_a_fold() -> crate::PredicateTest<Option<[FoldCase; 10]>> {
    use crate::Offset as _;
    let early = 1_649_953_800;
    let late = 1_649_957_400;
    let wall = Parsed {
      year: Some(2022),
      month: Some(4),
      day: Some(15),
      hour_div_12: Some(0),
      hour_mod_12: Some(1),
      minute: Some(30),
      ..Parsed::new()
    };
    let gap = Parsed {
      month: Some(9),
      hour_mod_12: Some(2),
      ..wall
    };
    let fields_at = |base: &Parsed, timestamp, offset| Parsed {
      timestamp,
      offset,
      ..*base
    };
    let readings = DstTester::new().map(|zone| {
      let blank = Parsed::new();
      [
        (wall, Err(NOT_ENOUGH)),
        (fields_at(&blank, Some(early), None), Ok((early, 32_400))),
        (fields_at(&blank, Some(late), None), Ok((late, 28_800))),
        (fields_at(&wall, Some(early), None), Ok((early, 32_400))),
        (fields_at(&wall, Some(late), None), Ok((late, 28_800))),
        (fields_at(&wall, None, Some(32_400)), Ok((early, 32_400))),
        (fields_at(&wall, None, Some(28_800)), Ok((late, 28_800))),
        (fields_at(&wall, None, Some(0)), Err(IMPOSSIBLE)),
        (fields_at(&wall, Some(early), Some(28_800)), Err(IMPOSSIBLE)),
        (gap, Err(IMPOSSIBLE)),
      ]
      .map(|(fields, expected)| (fields, fields.resolve_datetime_with_timezone(&zone), expected))
    });
    let occurrence_agrees = |&(_, ref result, expected): &FoldCase| {
      result
        .as_ref()
        .map(|instant| (instant.timestamp(), instant.offset().fix().local_minus_utc()))
        .map_err(|&failure| failure)
        == expected.map_err(crate::ZonedParseError::Fields)
    };
    strict_test_support::ensure_that(
      readings,
      "explicit UTC seconds and offsets select the same occurrence and reject contradictions",
      |cases| cases.as_ref().is_some_and(|rows| rows.iter().all(occurrence_agrees)),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Setter result and both independently parsed hour components.
  type HourReading = (crate::ParseResult<()>, Option<u32>, Option<u32>);

  #[test]
  fn rejected_hour_preserves_both_previously_parsed_components() -> crate::ComparisonTest<[HourReading; 5]> {
    let mut parsed = Parsed::new();
    let observe = |result, state: &Parsed| (result, state.hour_div_12(), state.hour_mod_12());
    let readings = [
      observe(parsed.set_hour12(7), &parsed),
      observe(parsed.set_hour(20), &parsed),
      observe(parsed.set_hour(19), &parsed),
      observe(parsed.set_hour(7), &parsed),
      observe(parsed.set_hour(24), &parsed),
    ];
    let expected = [
      (Ok(()), None, Some(7)),
      (Err(IMPOSSIBLE), None, Some(7)),
      (Ok(()), Some(1), Some(7)),
      (Err(IMPOSSIBLE), Some(1), Some(7)),
      (Err(OUT_OF_RANGE), Some(1), Some(7)),
    ];
    strict_test_support::ensure_eq(readings, expected, "failed hour checks leave both clock fields available for retry")
      .map(drop)
      .map_err(Box::new)
  }

  /// Numeric and meridiem writes, including accepted values and rejected state changes.
  type FieldWrites = (Vec<FieldWrite<i64>>, [FieldWrite<bool>; 3]);

  #[test]
  fn test_parsed_set_fields() -> crate::PredicateTest<FieldWrites> {
    let mut writes = Vec::new();
    let mut record = |fields: &mut Parsed, setter: super::NumericSetter, samples: &[(i64, crate::ParseResult<()>)]| {
      writes.extend(
        samples
          .iter()
          .map(|&(input, expected)| write_field(fields, setter, input, expected)),
      );
    };
    let conflict = Err(IMPOSSIBLE);
    let invalid = Err(OUT_OF_RANGE);
    let mut calendar = Parsed::new();
    record(&mut calendar, Parsed::set_year, &[
      (1987, Ok(())),
      (1986, conflict),
      (1988, conflict),
      (1987, Ok(())),
    ]);
    record(&mut calendar, Parsed::set_year_div_100, &[
      (20, Ok(())),
      (21, conflict),
      (19, conflict),
    ]);
    record(&mut calendar, Parsed::set_year_mod_100, &[
      (37, Ok(())),
      (38, conflict),
      (36, conflict),
    ]);
    let mut zero = Parsed::new();
    let year_setters: [super::NumericSetter; 3] = [Parsed::set_year, Parsed::set_year_div_100, Parsed::set_year_mod_100];
    for setter in year_setters {
      record(&mut zero, setter, &[(0, Ok(()))]);
    }
    let mut ancient = Parsed::new();
    record(&mut ancient, Parsed::set_year_div_100, &[(-1, invalid)]);
    record(&mut ancient, Parsed::set_year_mod_100, &[(-1, invalid)]);
    record(&mut ancient, Parsed::set_year, &[(-1, Ok(())), (-2, conflict), (0, conflict)]);
    record(&mut Parsed::new(), Parsed::set_year_div_100, &[
      (0x1_0000_0008, invalid),
      (8, Ok(())),
      (0x1_0000_0008, invalid),
    ]);
    record(&mut Parsed::new(), Parsed::set_isoyear_div_100, &[(99, Ok(()))]);
    record(&mut Parsed::new(), Parsed::set_month, &[
      (7, Ok(())),
      (1, conflict),
      (6, conflict),
      (8, conflict),
      (12, conflict),
    ]);
    record(&mut Parsed::new(), Parsed::set_month, &[(8, Ok(())), (0x1_0000_0008, invalid)]);
    let mut noon = Parsed::new();
    record(&mut noon, Parsed::set_hour, &[
      (12, Ok(())),
      (11, conflict),
      (13, conflict),
      (12, Ok(())),
    ]);
    let morning = write_field(&mut noon, Parsed::set_ampm, false, conflict);
    let afternoon = write_field(&mut noon, Parsed::set_ampm, true, Ok(()));
    record(&mut noon, Parsed::set_hour12, &[
      (12, Ok(())),
      (0, invalid),
      (1, conflict),
      (11, conflict),
    ]);
    let mut evening = Parsed::new();
    let night = write_field(&mut evening, Parsed::set_ampm, true, Ok(()));
    record(&mut evening, Parsed::set_hour12, &[(7, Ok(()))]);
    record(&mut evening, Parsed::set_hour, &[(7, conflict), (18, conflict), (19, Ok(()))]);
    record(&mut Parsed::new(), Parsed::set_timestamp, &[
      (1_234_567_890, Ok(())),
      (1_234_567_889, conflict),
      (1_234_567_891, conflict),
    ]);
    strict_test_support::ensure_that(
      (writes, [morning, afternoon, night]),
      "repeated fields agree and rejected writes preserve all earlier components",
      |observations| observations.0.iter().all(write_agrees) && observations.1.iter().all(write_agrees),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Full parser state before and after a setter, its argument, and both outcomes.
  type FieldWrite<Input> = (Parsed, Input, Parsed, crate::ParseResult<()>, crate::ParseResult<()>);

  /// Apply a setter once and retain the input, original state, and complete outcome.
  fn write_field<Input: Copy>(
    fields: &mut Parsed,
    setter: fn(&mut Parsed, Input) -> crate::ParseResult<()>,
    input: Input,
    expected: crate::ParseResult<()>,
  ) -> FieldWrite<Input> {
    let before = *fields;
    let result = setter(fields, input);
    (before, input, *fields, result, expected)
  }

  /// Check the setter outcome and verify that a rejected write is atomic.
  fn write_agrees<Input>(&(before, _, after, result, expected): &FieldWrite<Input>) -> bool {
    result == expected && (result.is_ok() || before == after)
  }

  #[test]
  fn test_parsed_set_range() -> crate::PredicateTest<Vec<FieldWrite<i64>>> {
    let min_year = i64::from(i32::MIN);
    let max_year = i64::from(i32::MAX);
    let limits: &[(super::NumericSetter, i64, i64)] = &[
      (Parsed::set_year, min_year, max_year),
      (Parsed::set_year_div_100, 0, max_year),
      (Parsed::set_year_mod_100, 0, 99),
      (Parsed::set_isoyear, min_year, max_year),
      (Parsed::set_isoyear_div_100, 0, max_year),
      (Parsed::set_isoyear_mod_100, 0, 99),
      (Parsed::set_quarter, 1, 4),
      (Parsed::set_month, 1, 12),
      (Parsed::set_week_from_sun, 0, 53),
      (Parsed::set_week_from_mon, 0, 53),
      (Parsed::set_isoweek, 1, 53),
      (Parsed::set_ordinal, 1, 366),
      (Parsed::set_day, 1, 31),
      (Parsed::set_hour12, 1, 12),
      (Parsed::set_hour, 0, 23),
      (Parsed::set_minute, 0, 59),
      (Parsed::set_second, 0, 60),
      (Parsed::set_nanosecond, 0, 999_999_999),
      (Parsed::set_timestamp, i64::MIN, i64::MAX),
      (Parsed::set_offset, min_year, max_year),
    ];
    let mut observations = Vec::new();
    for &(setter, first, last) in limits {
      let boundaries = [
        (first.checked_sub(1), Err(OUT_OF_RANGE)),
        (Some(first), Ok(())),
        (Some(last), Ok(())),
        (last.checked_add(1), Err(OUT_OF_RANGE)),
      ];
      observations.extend(
        boundaries
          .into_iter()
          .filter_map(|(number, expected)| number.map(|input| write_field(&mut Parsed::new(), setter, input, expected))),
      );
    }
    strict_test_support::ensure_that(
      observations,
      "each field accepts both endpoints and rejects the adjacent inputs without mutation",
      |rows| {
        rows
          .iter()
          .all(|&(before, _, after, result, expected)| result == expected && (before != after) == result.is_ok())
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Populate the supplied parser fields, leaving every other component unspecified.
  macro_rules! fields {
    ($($field:ident: $component:expr),* $(,)?) => { Parsed { $($field: Some($component),)* ..Parsed::new() } };
  }

  /// Parser input, original typed resolution, and independently expected coordinates or error.
  type Resolution<Input, Reading, Coordinates> = (Input, crate::ParseResult<Reading>, crate::ParseResult<Coordinates>);
  /// Keep the full failed case off the test's return stack.
  type FailedResolution<Input, Reading, Coordinates> = Box<strict_test_support::PredicateFailure<Resolution<Input, Reading, Coordinates>>>;

  /// Compare native fields and errors while retaining the complete parsing result.
  fn check_resolution<Input, Reading: Copy, Coordinates: PartialEq>(
    input: Input,
    result: crate::ParseResult<Reading>,
    expected: crate::ParseResult<Coordinates>,
    project: impl FnOnce(Reading) -> Coordinates,
  ) -> crate::CheckedSample<Resolution<Input, Reading, Coordinates>> {
    strict_test_support::ensure_that(
      (input, result, expected),
      "parsed fields resolve to the specified components or exact failure",
      |&(_, reading, ref wanted)| reading.map(project) == *wanted,
    )
    .map_err(Box::new)
  }

  /// Calendar coordinates independent of the packed date representation.
  type Calendar = (i32, u32, u32);
  /// Hour, minute, ordinary second and leap-aware nanosecond fraction.
  type ClockFields = (u32, u32, u32, u32);
  /// Parser fields and UTC displacement resolved against independent calendar and clock
  /// coordinates.
  type CivilResolution = Resolution<(i32, Parsed), crate::NaiveDateTime, (Calendar, ClockFields)>;

  /// Read all three public calendar components for comparison with a known date.
  fn calendar_fields(day: NaiveDate) -> Calendar {
    (day.year(), day.month(), day.day())
  }
  /// Read the hour, minute and leap-aware seconds from a resolved time of day.
  fn clock_fields(clock: NaiveTime) -> ClockFields {
    use crate::Timelike as _;
    (clock.hour(), clock.minute(), clock.second(), clock.nanosecond())
  }

  /// Parsed date fields and the independently expected calendar date.
  type CalendarCase = (Parsed, crate::ParseResult<Calendar>);

  /// Partial dates, two-digit years, and missing century information.
  static PARTIAL_DATES: &[CalendarCase] = &[
    (fields!(), Err(NOT_ENOUGH)),
    (fields!(year: 1984), Err(NOT_ENOUGH)),
    (fields!(year: 1984, month: 1), Err(NOT_ENOUGH)),
    (fields!(year: 1984, month: 1, day: 2), Ok((1984, 1, 2))),
    (fields!(year: 1984, day: 2), Err(NOT_ENOUGH)),
    (fields!(year_div_100: 19), Err(NOT_ENOUGH)),
    (fields!(year_div_100: 19, year_mod_100: 84), Err(NOT_ENOUGH)),
    (fields!(year_div_100: 19, year_mod_100: 84, month: 1), Err(NOT_ENOUGH)),
    (fields!(year_div_100: 19, year_mod_100: 84, month: 1, day: 2), Ok((1984, 1, 2))),
    (fields!(year_div_100: 19, year_mod_100: 84, day: 2), Err(NOT_ENOUGH)),
    (fields!(year_div_100: 19, month: 1, day: 2), Err(NOT_ENOUGH)),
    (fields!(year_mod_100: 70, month: 1, day: 2), Ok((1970, 1, 2))),
    (fields!(year_mod_100: 69, month: 1, day: 2), Ok((2069, 1, 2))),
    (fields!(year_div_100: 19, year_mod_100: 84, month: 2, day: 29), Ok((1984, 2, 29))),
    (fields!(year_div_100: 19, year_mod_100: 83, month: 2, day: 29), Err(OUT_OF_RANGE)),
    (fields!(year_div_100: 19, year_mod_100: 83, month: 13, day: 1), Err(OUT_OF_RANGE)),
    (fields!(year_div_100: 19, year_mod_100: 83, month: 12, day: 31), Ok((1983, 12, 31))),
    (fields!(year_div_100: 19, year_mod_100: 83, month: 12, day: 32), Err(OUT_OF_RANGE)),
    (fields!(year_div_100: 19, year_mod_100: 83, month: 12, day: 0), Err(OUT_OF_RANGE)),
    (fields!(year_div_100: 19, year_mod_100: 100, month: 1, day: 1), Err(OUT_OF_RANGE)),
    (fields!(year_div_100: 19, year_mod_100: -1, month: 1, day: 1), Err(OUT_OF_RANGE)),
    (fields!(year_div_100: 0, year_mod_100: 0, month: 1, day: 1), Ok((0, 1, 1))),
    (fields!(year_div_100: -1, year_mod_100: 42, month: 1, day: 1), Err(IMPOSSIBLE)),
  ];

  /// Consistent and conflicting Gregorian, ordinal and ISO week coordinates.
  static REDUNDANT_DATES: &[CalendarCase] = &[
    (fields!(year: 1984, year_div_100: 19, month: 1, day: 1), Ok((1984, 1, 1))),
    (fields!(year: 1984, year_div_100: 20, month: 1, day: 1), Err(IMPOSSIBLE)),
    (fields!(year: 1984, year_mod_100: 84, month: 1, day: 1), Ok((1984, 1, 1))),
    (fields!(year: 1984, year_mod_100: 83, month: 1, day: 1), Err(IMPOSSIBLE)),
    (
      fields!(year: 1984, year_div_100: 19, year_mod_100: 84, month: 1, day: 1),
      Ok((1984, 1, 1)),
    ),
    (
      fields!(year: 1984, year_div_100: 18, year_mod_100: 94, month: 1, day: 1),
      Err(IMPOSSIBLE),
    ),
    (
      fields!(year: 1984, year_div_100: 18, year_mod_100: 184, month: 1, day: 1),
      Err(OUT_OF_RANGE),
    ),
    (
      fields!(year: -1, year_div_100: 0, year_mod_100: -1, month: 1, day: 1),
      Err(OUT_OF_RANGE),
    ),
    (
      fields!(year: -1, year_div_100: -1, year_mod_100: 99, month: 1, day: 1),
      Err(IMPOSSIBLE),
    ),
    (fields!(year: -1, year_div_100: 0, month: 1, day: 1), Err(IMPOSSIBLE)),
    (fields!(year: -1, year_mod_100: 99, month: 1, day: 1), Err(IMPOSSIBLE)),
    (fields!(year: 2000, quarter: 1), Err(NOT_ENOUGH)),
    (fields!(year: 2000, quarter: 1, month: 1, day: 1), Ok((2000, 1, 1))),
    (fields!(year: 2000, quarter: 2, month: 4, day: 1), Ok((2000, 4, 1))),
    (fields!(year: 2000, quarter: 3, month: 7, day: 1), Ok((2000, 7, 1))),
    (fields!(year: 2000, quarter: 4, month: 10, day: 1), Ok((2000, 10, 1))),
    (fields!(year: 2000, quarter: 2, month: 3, day: 31), Err(IMPOSSIBLE)),
    (fields!(year: 2000, quarter: 4, month: 3, day: 31), Err(IMPOSSIBLE)),
    (fields!(year: 2000, week_from_mon: 0), Err(NOT_ENOUGH)),
    (fields!(year: 2000, week_from_sun: 0), Err(NOT_ENOUGH)),
    (fields!(year: 2000, weekday: Sun), Err(NOT_ENOUGH)),
    (fields!(year: 2000, week_from_mon: 0, weekday: Fri), Err(IMPOSSIBLE)),
    (fields!(year: 2000, week_from_sun: 0, weekday: Fri), Err(IMPOSSIBLE)),
    (fields!(year: 2000, week_from_mon: 0, weekday: Sat), Ok((2000, 1, 1))),
    (fields!(year: 2000, week_from_sun: 0, weekday: Sat), Ok((2000, 1, 1))),
    (fields!(year: 2000, week_from_mon: 0, weekday: Sun), Ok((2000, 1, 2))),
    (fields!(year: 2000, week_from_sun: 1, weekday: Sun), Ok((2000, 1, 2))),
    (fields!(year: 2000, week_from_mon: 1, weekday: Mon), Ok((2000, 1, 3))),
    (fields!(year: 2000, week_from_sun: 1, weekday: Mon), Ok((2000, 1, 3))),
    (fields!(year: 2000, week_from_mon: 1, weekday: Sat), Ok((2000, 1, 8))),
    (fields!(year: 2000, week_from_sun: 1, weekday: Sat), Ok((2000, 1, 8))),
    (fields!(year: 2000, week_from_mon: 1, weekday: Sun), Ok((2000, 1, 9))),
    (fields!(year: 2000, week_from_sun: 2, weekday: Sun), Ok((2000, 1, 9))),
    (fields!(year: 2000, week_from_mon: 2, weekday: Mon), Ok((2000, 1, 10))),
    (fields!(year: 2000, week_from_sun: 52, weekday: Sat), Ok((2000, 12, 30))),
    (fields!(year: 2000, week_from_sun: 53, weekday: Sun), Ok((2000, 12, 31))),
    (fields!(year: 2000, week_from_sun: 53, weekday: Mon), Err(IMPOSSIBLE)),
    (fields!(year: 2000, week_from_sun: u32::MAX, weekday: Mon), Err(OUT_OF_RANGE)),
    (fields!(year: 2006, week_from_sun: 0, weekday: Sat), Err(IMPOSSIBLE)),
    (fields!(year: 2006, week_from_sun: 1, weekday: Sun), Ok((2006, 1, 1))),
    (
      fields!(year: 2000, week_from_mon: 1, week_from_sun: 1, weekday: Sat),
      Ok((2000, 1, 8)),
    ),
    (
      fields!(year: 2000, week_from_mon: 1, week_from_sun: 2, weekday: Sun),
      Ok((2000, 1, 9)),
    ),
    (
      fields!(year: 2000, week_from_mon: 1, week_from_sun: 1, weekday: Sun),
      Err(IMPOSSIBLE),
    ),
    (
      fields!(year: 2000, week_from_mon: 2, week_from_sun: 2, weekday: Sun),
      Err(IMPOSSIBLE),
    ),
    (fields!(isoyear: 2004, isoweek: 53), Err(NOT_ENOUGH)),
    (fields!(isoyear: 2004, isoweek: 53, weekday: Fri), Ok((2004, 12, 31))),
    (fields!(isoyear: 2004, isoweek: 53, weekday: Sat), Ok((2005, 1, 1))),
    (fields!(isoyear: 2004, isoweek: u32::MAX, weekday: Sat), Err(OUT_OF_RANGE)),
    (fields!(isoyear: 2005, isoweek: 0, weekday: Thu), Err(OUT_OF_RANGE)),
    (fields!(isoyear: 2005, isoweek: 5, weekday: Thu), Ok((2005, 2, 3))),
    (fields!(isoyear: 2005, weekday: Thu), Err(NOT_ENOUGH)),
    (fields!(ordinal: 123), Err(NOT_ENOUGH)),
    (fields!(year: 2000, ordinal: 0), Err(OUT_OF_RANGE)),
    (fields!(year: 2000, ordinal: 1), Ok((2000, 1, 1))),
    (fields!(year: 2000, ordinal: 60), Ok((2000, 2, 29))),
    (fields!(year: 2000, ordinal: 61), Ok((2000, 3, 1))),
    (fields!(year: 2000, ordinal: 366), Ok((2000, 12, 31))),
    (fields!(year: 2000, ordinal: 367), Err(OUT_OF_RANGE)),
    (fields!(year: 2000, ordinal: u32::MAX), Err(OUT_OF_RANGE)),
    (fields!(year: 2100, ordinal: 0), Err(OUT_OF_RANGE)),
    (fields!(year: 2100, ordinal: 1), Ok((2100, 1, 1))),
    (fields!(year: 2100, ordinal: 59), Ok((2100, 2, 28))),
    (fields!(year: 2100, ordinal: 60), Ok((2100, 3, 1))),
    (fields!(year: 2100, ordinal: 365), Ok((2100, 12, 31))),
    (fields!(year: 2100, ordinal: 366), Err(OUT_OF_RANGE)),
    (fields!(year: 2100, ordinal: u32::MAX), Err(OUT_OF_RANGE)),
    (
      fields!(year: 2014, month: 12, day: 31, ordinal: 365, isoyear: 2015, isoweek: 1,
                          week_from_sun: 52, week_from_mon: 52, weekday: Wed),
      Ok((2014, 12, 31)),
    ),
    (
      fields!(year: 2014, month: 12, ordinal: 365, isoyear: 2015, isoweek: 1,
                          week_from_sun: 52, week_from_mon: 52),
      Ok((2014, 12, 31)),
    ),
    (
      fields!(year: 2014, month: 12, day: 31, ordinal: 365, isoyear: 2014, isoweek: 53,
                          week_from_sun: 52, week_from_mon: 52, weekday: Wed),
      Err(IMPOSSIBLE),
    ),
    (
      fields!(year: 2012, isoyear: 2015, isoweek: 1,
                          week_from_sun: 52, week_from_mon: 52),
      Err(NOT_ENOUGH),
    ),
    (fields!(year_div_100: 20, isoyear_mod_100: 15, ordinal: 366), Err(NOT_ENOUGH)),
  ];

  #[test]
  fn test_parsed_to_naive_date() -> Result<(), FailedResolution<Parsed, NaiveDate, Calendar>> {
    let max_year = NaiveDate::MAX.year();
    let following_year = max_year.saturating_add(1);
    let limits: [CalendarCase; 2] = [
      (
        fields!(year_div_100: max_year.div_euclid(100),
                          year_mod_100: max_year.rem_euclid(100), month: 1, day: 1),
        Ok((max_year, 1, 1)),
      ),
      (
        fields!(year_div_100: following_year.div_euclid(100),
                          year_mod_100: following_year.rem_euclid(100), month: 1, day: 1),
        Err(OUT_OF_RANGE),
      ),
    ];
    PARTIAL_DATES
      .iter()
      .chain(&limits)
      .chain(REDUNDANT_DATES)
      .copied()
      .try_for_each(|(input, expected)| check_resolution(input, input.resolve_naive_date(), expected, calendar_fields).map(drop))
  }

  #[test]
  fn test_parsed_to_naive_time() -> Result<(), FailedResolution<Parsed, NaiveTime, ClockFields>> {
    let hmsn = |hour, minute, second, nanos| Ok((hour, minute, second, nanos));
    let hms = |hour, minute, second| hmsn(hour, minute, second, 0);
    let cases = [
      (fields!(), Err(NOT_ENOUGH)),
      (fields!(hour_div_12: 0), Err(NOT_ENOUGH)),
      (fields!(hour_div_12: 0, hour_mod_12: 1), Err(NOT_ENOUGH)),
      (fields!(hour_div_12: 0, hour_mod_12: 1, minute: 23), hms(1, 23, 0)),
      (fields!(hour_div_12: 0, hour_mod_12: 1, minute: 23, second: 45), hms(1, 23, 45)),
      (
        fields!(hour_div_12: 0, hour_mod_12: 1, minute: 23, second: 45,
                          nanosecond: 678_901_234),
        hmsn(1, 23, 45, 678_901_234),
      ),
      (fields!(hour_div_12: 1, hour_mod_12: 11, minute: 45, second: 6), hms(23, 45, 6)),
      (fields!(hour_mod_12: 1, minute: 23), Err(NOT_ENOUGH)),
      (
        fields!(hour_div_12: 0, hour_mod_12: 1, minute: 23, nanosecond: 456_789_012),
        Err(NOT_ENOUGH),
      ),
      (fields!(hour_div_12: 2, hour_mod_12: 0, minute: 0), Err(OUT_OF_RANGE)),
      (fields!(hour_div_12: 1, hour_mod_12: 12, minute: 0), Err(OUT_OF_RANGE)),
      (fields!(hour_div_12: 0, hour_mod_12: 1, minute: 60), Err(OUT_OF_RANGE)),
      (fields!(hour_div_12: 0, hour_mod_12: 1, minute: 23, second: 61), Err(OUT_OF_RANGE)),
      (
        fields!(hour_div_12: 0, hour_mod_12: 1, minute: 23, second: 34,
                          nanosecond: 1_000_000_000),
        Err(OUT_OF_RANGE),
      ),
      (
        fields!(hour_div_12: 0, hour_mod_12: 1, minute: 23, second: 60),
        hmsn(1, 23, 59, 1_000_000_000),
      ),
      (
        fields!(hour_div_12: 0, hour_mod_12: 1, minute: 23, second: 60,
                          nanosecond: 999_999_999),
        hmsn(1, 23, 59, 1_999_999_999),
      ),
    ];
    cases
      .into_iter()
      .try_for_each(|(input, expected)| check_resolution(input, input.resolve_naive_time(), expected, clock_fields).map(drop))
  }

  /// Offset, parsed fields and independent local calendar and clock coordinates.
  type CivilCase = ((i32, Parsed), crate::ParseResult<(Calendar, ClockFields)>);

  /// The same local reading spelled with redundant Gregorian, ISO week, and clock fields.
  /// Compare a matching UTC timestamp, a conflicting one, and a matching timestamp east of UTC.
  const YEAR_END_READING: Parsed = fields!(
    year: 2014, year_div_100: 20, year_mod_100: 14, month: 12, day: 31,
    ordinal: 365, isoyear: 2015, isoyear_div_100: 20, isoyear_mod_100: 15,
    isoweek: 1, week_from_sun: 52, week_from_mon: 52, weekday: Wed,
    hour_div_12: 0, hour_mod_12: 4, minute: 26, second: 40, nanosecond: 12_345_678
  );

  /// Ordinary timestamps and explicit or inferred clock fields.
  static CIVIL_FIELDS: &[CivilCase] = &[
    ((0, fields!()), Err(NOT_ENOUGH)),
    (
      (
        0,
        fields!(year: 2015, month: 1, day: 30,
                          hour_div_12: 1, hour_mod_12: 2, minute: 38),
      ),
      Ok(((2015, 1, 30), (14, 38, 0, 0))),
    ),
    (
      (
        0,
        fields!(year: 1997, month: 1, day: 30,
                          hour_div_12: 1, hour_mod_12: 2, minute: 38, second: 5),
      ),
      Ok(((1997, 1, 30), (14, 38, 5, 0))),
    ),
    (
      (
        0,
        fields!(year: 2012, ordinal: 34, hour_div_12: 0, hour_mod_12: 5,
                          minute: 6, second: 7, nanosecond: 890_123_456),
      ),
      Ok(((2012, 2, 3), (5, 6, 7, 890_123_456))),
    ),
    ((0, fields!(timestamp: 0)), Ok(((1970, 1, 1), (0, 0, 0, 0)))),
    ((0, fields!(timestamp: 1, nanosecond: 0)), Ok(((1970, 1, 1), (0, 0, 1, 0)))),
    ((0, fields!(timestamp: 1, nanosecond: 1)), Ok(((1970, 1, 1), (0, 0, 1, 1)))),
    ((0, fields!(timestamp: 1_420_000_000)), Ok(((2014, 12, 31), (4, 26, 40, 0)))),
    ((0, fields!(timestamp: -0x1_0000_0000)), Ok(((1833, 11, 24), (17, 31, 44, 0)))),
    (
      (0, Parsed {
        timestamp: Some(1_420_000_000),
        ..YEAR_END_READING
      }),
      Ok(((2014, 12, 31), (4, 26, 40, 12_345_678))),
    ),
    (
      (0, Parsed {
        timestamp: Some(1_419_999_999),
        ..YEAR_END_READING
      }),
      Err(IMPOSSIBLE),
    ),
    (
      (32_400, Parsed {
        timestamp: Some(1_419_967_600),
        ..YEAR_END_READING
      }),
      Ok(((2014, 12, 31), (4, 26, 40, 12_345_678))),
    ),
  ];

  /// Keep the civil minute fixed at 2012-06-30 23:59 while varying the second and its
  /// Unix timestamp. The leap second can use either adjacent Unix timestamp.
  const fn june_2012_leap_minute(second: u32, timestamp: i64) -> Parsed {
    fields!(year: 2012, ordinal: 182, hour_div_12: 1, hour_mod_12: 11,
      minute: 59, second: second, timestamp: timestamp)
  }

  /// Leap-second timestamps and conflicting calendar or clock fields.
  static LEAP_AND_CONFLICTING_SECONDS: &[CivilCase] = &[
    ((0, fields!(second: 59, timestamp: 1_341_100_798)), Err(IMPOSSIBLE)),
    (
      (0, fields!(second: 59, timestamp: 1_341_100_799)),
      Ok(((2012, 6, 30), (23, 59, 59, 0))),
    ),
    ((0, fields!(second: 59, timestamp: 1_341_100_800)), Err(IMPOSSIBLE)),
    (
      (0, fields!(second: 60, timestamp: 1_341_100_799)),
      Ok(((2012, 6, 30), (23, 59, 59, 1_000_000_000))),
    ),
    (
      (0, fields!(second: 60, timestamp: 1_341_100_800)),
      Ok(((2012, 6, 30), (23, 59, 59, 1_000_000_000))),
    ),
    ((0, fields!(second: 0, timestamp: 1_341_100_800)), Ok(((2012, 7, 1), (0, 0, 0, 0)))),
    ((0, fields!(second: 1, timestamp: 1_341_100_800)), Err(IMPOSSIBLE)),
    ((0, fields!(second: 60, timestamp: 1_341_100_801)), Err(IMPOSSIBLE)),
    ((0, june_2012_leap_minute(59, 1_341_100_798)), Err(IMPOSSIBLE)),
    ((0, june_2012_leap_minute(59, 1_341_100_799)), Ok(((2012, 6, 30), (23, 59, 59, 0)))),
    ((0, june_2012_leap_minute(59, 1_341_100_800)), Err(IMPOSSIBLE)),
    (
      (0, june_2012_leap_minute(60, 1_341_100_799)),
      Ok(((2012, 6, 30), (23, 59, 59, 1_000_000_000))),
    ),
    (
      (0, june_2012_leap_minute(60, 1_341_100_800)),
      Ok(((2012, 6, 30), (23, 59, 59, 1_000_000_000))),
    ),
    (
      (
        0,
        fields!(year: 2012, ordinal: 183, hour_div_12: 0, hour_mod_12: 0,
                          minute: 0, second: 0, timestamp: 1_341_100_800),
      ),
      Ok(((2012, 7, 1), (0, 0, 0, 0))),
    ),
    (
      (
        0,
        fields!(year: 2012, ordinal: 183, hour_div_12: 0, hour_mod_12: 0,
                          minute: 0, second: 1, timestamp: 1_341_100_800),
      ),
      Err(IMPOSSIBLE),
    ),
    ((0, june_2012_leap_minute(60, 1_341_100_801)), Err(IMPOSSIBLE)),
    (
      (
        0,
        fields!(year: 2015, month: 1, day: 20, weekday: Tue,
                          hour_div_12: 2, hour_mod_12: 1, minute: 35, second: 20),
      ),
      Err(OUT_OF_RANGE),
    ),
  ];

  #[test]
  fn test_parsed_to_naive_datetime_with_offset() -> crate::PredicateTest<CivilResolution> {
    let limits: [CivilCase; 3] = [
      (
        (0, fields!(timestamp: crate::NaiveDateTime::MIN.and_utc().timestamp())),
        Ok(((NaiveDate::MIN.year(), 1, 1), (0, 0, 0, 0))),
      ),
      ((0, fields!(timestamp: -62_167_219_200)), Ok(((0, 1, 1), (0, 0, 0, 0)))),
      (
        (0, fields!(timestamp: crate::NaiveDateTime::MAX.and_utc().timestamp())),
        Ok(((NaiveDate::MAX.year(), 12, 31), (23, 59, 59, 0))),
      ),
    ];
    CIVIL_FIELDS
      .iter()
      .chain(&limits)
      .chain(LEAP_AND_CONFLICTING_SECONDS)
      .copied()
      .try_for_each(|((offset, fields), expected)| {
        check_resolution(
          (offset, fields),
          fields.resolve_naive_datetime_with_offset(offset),
          expected,
          |instant| (calendar_fields(instant.date()), clock_fields(instant.time())),
        )
        .map(drop)
      })
  }

  #[test]
  fn test_parsed_to_datetime() -> crate::PredicateTest<FixedReading> {
    let morning = Parsed {
      year: Some(2014),
      ordinal: Some(365),
      hour_div_12: Some(0),
      hour_mod_12: Some(4),
      minute: Some(26),
      second: Some(40),
      nanosecond: Some(12_345_678),
      ..Parsed::new()
    };
    let cases = [
      (
        Parsed {
          offset: Some(0),
          ..Parsed::new()
        },
        Err(NOT_ENOUGH),
      ),
      (morning, Err(NOT_ENOUGH)),
      (
        Parsed {
          offset: Some(0),
          ..morning
        },
        Ok((4, 26, 40, 0)),
      ),
      (
        Parsed {
          hour_div_12: Some(1),
          hour_mod_12: Some(1),
          offset: Some(32_400),
          ..morning
        },
        Ok((13, 26, 40, 32_400)),
      ),
      (
        Parsed {
          hour_mod_12: Some(1),
          minute: Some(42),
          second: Some(4),
          offset: Some(-9_876),
          ..morning
        },
        Ok((1, 42, 4, -9_876)),
      ),
      (
        Parsed {
          year: Some(2015),
          ordinal: Some(1),
          offset: Some(86_400),
          ..morning
        },
        Err(OUT_OF_RANGE),
      ),
    ];
    cases.into_iter().try_for_each(|(fields, expected)| {
      strict_test_support::ensure_that(
        (fields, fields.resolve_datetime(), expected),
        "offset, wall fields and failure reason agree",
        |&(_, ref result, desired)| match (result.as_ref(), desired) {
          (Ok(instant), Ok((hour, minute, second, seconds))) => {
            let wall = NaiveDate::from_ymd_opt(2014, 12, 31).and_then(|day| day.and_hms_nano_opt(hour, minute, second, 12_345_678));
            instant.naive_local() == wall && instant.offset().local_minus_utc() == seconds
          }
          (Err(actual), Err(wanted)) => *actual == wanted,
          _ => false,
        },
      )
      .map(drop)
      .map_err(Box::new)
    })
  }

  /// Parsed fields, actual mapping and the expected wall clock and offset.
  type FixedReading = (
    Parsed,
    crate::ParseResult<crate::DateTime<FixedOffset>>,
    crate::ParseResult<(u32, u32, u32, i32)>,
  );

  #[test]
  fn test_parsed_to_datetime_with_timezone() -> crate::PredicateTest<Option<Vec<ZonedReading>>> {
    let wall = Parsed {
      year: Some(2014),
      ordinal: Some(365),
      minute: Some(26),
      second: Some(40),
      nanosecond: Some(12_345_678),
      ..Parsed::new()
    };
    let samples = FixedOffset::east_opt(32_400).map(|east| {
      [
        (
          Parsed {
            hour_div_12: Some(0),
            hour_mod_12: Some(4),
            offset: Some(0),
            ..wall
          },
          true,
          12_345_678,
        ),
        (
          Parsed {
            hour_div_12: Some(1),
            hour_mod_12: Some(1),
            offset: Some(32_400),
            ..wall
          },
          false,
          12_345_678,
        ),
        (
          Parsed {
            timestamp: Some(1_420_000_000),
            offset: Some(0),
            ..Parsed::new()
          },
          true,
          0,
        ),
        (
          Parsed {
            timestamp: Some(1_420_000_000),
            offset: Some(32_400),
            ..Parsed::new()
          },
          false,
          0,
        ),
      ]
      .into_iter()
      .map(|(fields, in_utc, nanos)| {
        (
          fields,
          in_utc,
          nanos,
          fields.resolve_datetime_with_timezone(&Utc),
          fields.resolve_datetime_with_timezone(&east),
        )
      })
      .collect::<Vec<_>>()
    });
    let matches_zone = |&(_, in_utc, nanos, ref utc, ref fixed): &ZonedReading| {
      let expected = crate::DateTime::from_timestamp(1_420_000_000, nanos);
      let conflict = crate::ZonedParseError::Fields(IMPOSSIBLE);
      if in_utc {
        utc.as_ref().is_ok_and(|instant| Some(*instant) == expected) && fixed.as_ref().err() == Some(&conflict)
      } else {
        utc.as_ref().err() == Some(&conflict)
          && fixed
            .as_ref()
            .is_ok_and(|instant| Some(instant.to_utc()) == expected && instant.offset().local_minus_utc() == 32_400)
      }
    };
    strict_test_support::ensure_that(
      samples,
      "parsed offsets must agree with the given timezone at both calendar and timestamp inputs",
      |readings: &Option<Vec<ZonedReading>>| readings.as_ref().is_some_and(|rows| rows.iter().all(matches_zone)),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Both supplied timezone resolutions for the same calendar fields or Unix timestamp.
  type ZonedReading = (Parsed, bool, u32, CertainZone<Utc>, CertainZone<FixedOffset>);

  /// Original fields and the result of resolving them under partial timezone rules.
  type PartialZone = (
    Parsed,
    Result<crate::DateTime<EpochRules>, crate::ZonedParseError<RulesUnavailable>>,
  );

  #[test]
  fn distinguishes_field_errors_from_unavailable_utc_offsets() -> crate::PredicateTest<[PartialZone; 4]> {
    let rules = EpochRules::default();
    let rows = [Some(0), Some(1), Some(i64::MAX), None].map(|timestamp| {
      let fields = Parsed {
        timestamp,
        ..Parsed::new()
      };
      let result = fields.resolve_datetime_with_timezone(&rules);
      (fields, result)
    });
    strict_test_support::ensure_that(rows, "parsing preserves UTC source errors independently of malformed or incomplete fields", |&[(_, ref epoch), (_, ref missing), (_, ref large), (_, ref empty)]| {
      epoch.as_ref().is_ok_and(|clock| *clock == crate::DateTime::UNIX_EPOCH)
        && matches!(*missing, Err(crate::ZonedParseError::Offset { instant, source: RulesUnavailable(requested) }) if instant.timestamp() == 1 && instant.naive_utc() == requested)
        && large == &Err(crate::ZonedParseError::Fields(OUT_OF_RANGE))
        && empty == &Err(crate::ZonedParseError::Fields(NOT_ENOUGH))
    }).map(drop).map_err(Box::new)
  }

  /// A parse error and the original typed cause exposed by the standard error interface.
  #[cfg(any(feature = "std", feature = "core-error"))]
  type ReportedCause = (
    crate::ZonedParseError<RulesUnavailable>,
    Option<RulesUnavailable>,
    Option<crate::ParseError>,
  );

  #[cfg(any(feature = "std", feature = "core-error"))]
  #[test]
  fn zoned_errors_expose_the_native_causes_to_error_consumers() -> crate::ComparisonTest<[ReportedCause; 2]> {
    use core::error::Error as _;

    use crate::ZonedParseError;

    let instant = crate::DateTime::from_timestamp_nanos(1);
    let unavailable = RulesUnavailable(instant.naive_utc());
    let offset = ZonedParseError::Offset {
      instant,
      source: unavailable,
    };
    let inconsistent = ZonedParseError::Fields(IMPOSSIBLE);
    let reported = [offset, inconsistent].map(|failure| {
      let cause = failure.source();
      (
        failure,
        cause.and_then(|source| source.downcast_ref::<RulesUnavailable>()).copied(),
        cause.and_then(|source| source.downcast_ref::<crate::ParseError>()).copied(),
      )
    });
    strict_test_support::ensure_eq(
      reported,
      [(offset, Some(unavailable), None), (inconsistent, None, Some(IMPOSSIBLE))],
      "zone lookup failures and inconsistent fields keep their respective typed causes",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn monday_based_week_22_resolves_on_either_side_of_june() -> Result<(), FailedResolution<Parsed, NaiveDate, Calendar>> {
    [(2002, 6, 3), (2001, 5, 28)].into_iter().try_for_each(|expected| {
      let input = fields!(year: expected.0, week_from_mon: 22, weekday: Mon);
      check_resolution(input, input.resolve_naive_date(), Ok(expected), calendar_fields).map(drop)
    })
  }
}
