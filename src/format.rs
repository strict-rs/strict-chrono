// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! Formatting (and parsing) utilities for date and time.
//!
//! This module provides the common types and routines to implement,
//! for example, [`DateTime::format_with_pattern`](../struct.DateTime.html#method.format_with_pattern) or
//! [`DateTime::parse_from_str`](../struct.DateTime.html#method.parse_from_str) methods.
//! For most cases you should use these high-level interfaces.
//!
//! Internally the formatting and parsing shares the same abstract **formatting items**,
//! which are just an [`Iterator`](https://doc.rust-lang.org/std/iter/trait.Iterator.html) of
//! the [`Item`](./enum.Item.html) type.
//! They are generated from more readable **format strings**;
//! currently Chrono supports a built-in syntax closely resembling
//! C's `strftime` format. The available options can be found [here](./strftime/index.html).
//!
//! # Example
//! ```
//! # #[cfg(feature = "alloc")]
//! # fn main() -> impl std::process::Termination {
//! use chrono::NaiveDateTime;
//! use chrono::TimeZone;
//! use chrono::Utc;
//!
//! let pattern = "%Y-%m-%d %H:%M:%S";
//! let round_trip = Utc.with_ymd_and_hms(2020, 11, 10, 0, 1, 32).single().map(|instant| {
//!   let mut text = String::new();
//!   let written = instant.format_with_pattern(pattern).write_to(&mut text);
//!   let parsed = written.is_ok().then(|| NaiveDateTime::parse_from_str(&text, pattern));
//!   (instant, text, written, parsed)
//! });
//! strict_test_support::ensure_that(
//!   round_trip,
//!   "format and parse the UTC clock fields",
//!   |reading| {
//!     reading.as_ref().is_some_and(|(instant, text, written, parsed)| {
//!       text == "2020-11-10 00:01:32" && written.is_ok() && *parsed == Some(Ok(instant.naive_utc()))
//!     })
//!   },
//! )
//! .map(drop)
//! # }
//! # #[cfg(not(feature = "alloc"))]
//! # fn main() {}
//! ```

#[cfg(all(feature = "alloc", not(feature = "std"), not(test)))]
use alloc::boxed::Box;
use core::convert::Infallible;
#[cfg(all(feature = "core-error", not(feature = "std")))]
use core::error::Error;
use core::fmt;
use core::num::TryFromIntError;
use core::str::FromStr;
#[cfg(feature = "std")]
use std::error::Error;

use crate::DateTime;
#[cfg(feature = "alloc")]
use crate::Datelike as _;
use crate::FixedOffset;
use crate::Month;
use crate::NaiveDate;
#[cfg(any(feature = "alloc", feature = "serde"))]
use crate::NaiveDateTime;
use crate::NaiveTime;
use crate::ParseMonthError;
use crate::ParseWeekdayError;
use crate::Weekday;

mod formatting;
mod parsed;

// due to the size of parsing routines, they are in separate modules.
mod parse;
mod scan;

pub mod strftime;

#[cfg(any(feature = "alloc", feature = "unstable-locales"))]
mod locales;

#[cfg(feature = "alloc")]
pub use formatting::DelayedFormat;
pub use formatting::SecondsFormat;
#[cfg(feature = "unstable-locales")]
pub use locales::Locale;
pub use parse::parse;
pub use parse::parse_and_remainder;
pub use parsed::Parsed;
pub use strftime::StrftimeItems;

/// Three zero-padded numeric fields with separators and optional trailing directives.
macro_rules! separated_fields {
  ($first:ident, $second:ident, $third:ident, $separator:literal $(, $trailing:expr)* $(,)?) => {
    &[
      Item::Numeric(Numeric::$first, Pad::Zero),
      Item::Space(""),
      Item::Literal($separator),
      Item::Numeric(Numeric::$second, Pad::Zero),
      Item::Space(""),
      Item::Literal($separator),
      Item::Numeric(Numeric::$third, Pad::Zero),
      $($trailing,)*
    ]
  };
}

/// Shared Gregorian fields for the ISO-compatible date parsers.
pub(crate) const ISO_DATE_FIELDS: &[Item<'static>] = separated_fields!(Year, Month, Day, "-");

/// Shared clock fields including the optional fractional second and trailing whitespace.
pub(crate) const ISO_TIME_FIELDS: &[Item<'static>] =
  separated_fields!(Hour, Minute, Second, ":", Item::Fixed(Fixed::Nanosecond), Item::Space(""));

/// Write a local calendar reading and offset in the extended RFC 3339 representation.
///
/// # Errors
///
/// Returns an error if the writer rejects the output.
#[cfg(any(feature = "alloc", feature = "serde"))]
pub(crate) fn write_rfc3339(
  writer: &mut (impl fmt::Write + ?Sized),
  local: NaiveDateTime,
  offset: FixedOffset,
  precision: SecondsFormat,
  use_z: bool,
) -> fmt::Result {
  write!(writer, "{}T", local.date())?;
  local.time().write_hms(writer, precision)?;
  OffsetFormat {
    precision:  OffsetPrecision::Minutes,
    colons:     Colons::Colon,
    allow_zulu: use_z,
    padding:    Pad::Zero,
  }
  .write_offset(writer, offset)
}

/// Write an English RFC 2822 timestamp with a four-digit year and minute offset.
///
/// # Errors
///
/// Returns an error if the year or a calendar name cannot be represented or the writer rejects
/// the output.
#[cfg(feature = "alloc")]
pub(crate) fn write_rfc2822(writer: &mut (impl fmt::Write + ?Sized), local: NaiveDateTime, offset: FixedOffset) -> fmt::Result {
  use self::formatting::calendar_name;
  use self::locales::default_locale;
  use self::locales::short_months;
  use self::locales::short_weekdays;

  let year = local.year();
  if !(0..=9999).contains(&year) {
    return Err(fmt::Error);
  }
  let english = default_locale();
  let weekday = calendar_name(short_weekdays(english), local.weekday().num_days_from_sunday())?;
  let month = calendar_name(short_months(english), local.month0())?;
  write!(writer, "{weekday}, {} {month} {year:04} ", local.day())?;
  local.time().write_hms(writer, SecondsFormat::Secs)?;
  writer.write_char(' ')?;
  OffsetFormat {
    precision:  OffsetPrecision::Minutes,
    colons:     Colons::None,
    allow_zulu: false,
    padding:    Pad::Zero,
  }
  .write_offset(writer, offset)
}

/// Consume exactly the requested number of decimal digits into a date or time component.
fn decimal_field<Field: TryFrom<i64, Error = TryFromIntError>>(input: &str, width: usize) -> ParseResult<(&str, Field)> {
  let (remaining, digits) = scan::number(input, width, width)?;
  Ok((remaining, Field::try_from(digits)?))
}

/// Decode strict RFC 3339 fields, requiring the complete input and a numeric or Zulu offset.
///
/// The date and clock fields follow RFC 3339 §5.6: four year digits, two digits for each other
/// component, and a mandatory hour and minute offset or Zulu designator. For compatibility the
/// separator also accepts a space and the letter designators accept either case. Consume any
/// additional fractional digits after the nine retained as nanoseconds.
///
/// # Errors
///
/// Returns the native parse error for invalid or incomplete input.
#[allow(
  clippy::single_call_fn,
  reason = "keeps the complete RFC 3339 wire grammar separate from DateTime construction and the relaxed strftime grammar"
)]
pub(crate) fn parse_rfc3339(input: &str) -> ParseResult<DateTime<FixedOffset>> {
  if input.len() < 19 {
    return Err(TOO_SHORT);
  }
  let (after_year, year) = decimal_field(input, 4)?;
  let (after_month, month) = decimal_field(scan::char(after_year, '-')?, 2)?;
  let (after_day, day) = decimal_field(scan::char(after_month, '-')?, 2)?;
  let calendar_day = NaiveDate::from_ymd_opt(year, month, day).ok_or(OUT_OF_RANGE)?;

  let time_text = after_day.strip_prefix(['T', 't', ' ']).ok_or(INVALID)?;
  let (after_hour, hour) = decimal_field(time_text, 2)?;
  let (after_minute, minute) = decimal_field(scan::char(after_hour, ':')?, 2)?;
  let (after_second, second) = decimal_field(scan::char(after_minute, ':')?, 2)?;
  let (zone_text, fraction) = match after_second.strip_prefix('.') {
    Some(digits) => scan::nanosecond(digits)?,
    None => (after_second, 0),
  };
  let (clock_second, nanos) = if second == 60 {
    (59, fraction.saturating_add(1_000_000_000))
  } else {
    (second, fraction)
  };
  let time = NaiveTime::from_hms_nano_opt(hour, minute, clock_second, nanos).ok_or(OUT_OF_RANGE)?;
  let (trailing, displacement) = scan::OffsetSyntax::Rfc3339.scan(zone_text)?;
  if !trailing.is_empty() {
    return Err(TOO_LONG);
  }
  // RFC 3339 offsets are limited to ±23:59. The scanner rejects minutes above 59, and the
  // fixed-offset constructor rejects an absolute displacement of 24 hours or more.
  let zone = FixedOffset::east_opt(displacement).ok_or(OUT_OF_RANGE)?;
  calendar_day
    .and_time(time)
    .and_local_timezone(&zone)
    .single()
    .ok_or(OUT_OF_RANGE)
}

/// Text written through `Display`, including any prefix left by a failed format.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct DisplayReading {
  /// Text accepted by the writer before formatting completed or failed.
  text:   String,
  /// The formatter's original outcome.
  result: fmt::Result,
}

#[cfg(test)]
impl DisplayReading {
  /// Capture a display operation without converting formatter errors to panics.
  #[must_use]
  pub(crate) fn record(value: &impl fmt::Display) -> Self {
    use core::fmt::Write as _;
    let mut text = String::new();
    let result = write!(&mut text, "{value}");
    Self {
      text,
      result,
    }
  }

  /// Compare an expected spelling only when formatting completed.
  #[must_use]
  pub(crate) fn matches(&self, expected: &str) -> bool {
    self.result.is_ok() && self.text == expected
  }
}

/// Padding characters for numeric items.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
pub enum Pad {
  /// No padding.
  None,
  /// Zero (`0`) padding.
  Zero,
  /// Space padding.
  Space,
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  Pad;
  Self::None => "None";
  Self::Zero => "Zero";
  Self::Space => "Space";
}

/// Numeric item types.
/// They have associated formatting width (FW) and parsing width (PW).
///
/// The **formatting width** is the minimal width to be formatted.
/// If the number is too short, and the padding is not [`Pad::None`](./enum.Pad.html#variant.None),
/// then it is left-padded.
/// If the number is too long or (in some cases) negative, it is printed as is.
///
/// The **parsing width** is the maximal width to be scanned.
/// The parser only tries to consume from one to given number of digits (greedily).
/// It also trims the preceding whitespace if any.
/// It cannot parse the negative number, so some date and time cannot be formatted then
/// parsed with the same formatting items.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Numeric {
  /// Full Gregorian year (FW=4, PW=∞).
  /// May accept years before 1 BCE or after 9999 CE, given an initial sign (+/-).
  Year,
  /// Gregorian year divided by 100 (century number; FW=PW=2). Implies the non-negative year.
  YearDiv100,
  /// Gregorian year modulo 100 (FW=PW=2). Cannot be negative.
  YearMod100,
  /// Year in the ISO week date (FW=4, PW=∞).
  /// May accept years before 1 BCE or after 9999 CE, given an initial sign.
  IsoYear,
  /// Year in the ISO week date, divided by 100 (FW=PW=2). Implies the non-negative year.
  IsoYearDiv100,
  /// Year in the ISO week date, modulo 100 (FW=PW=2). Cannot be negative.
  IsoYearMod100,
  /// Quarter (FW=PW=1).
  Quarter,
  /// Month (FW=PW=2).
  Month,
  /// Day of the month (FW=PW=2).
  Day,
  /// Week number, where the week 1 starts at the first Sunday of January (FW=PW=2).
  WeekFromSun,
  /// Week number, where the week 1 starts at the first Monday of January (FW=PW=2).
  WeekFromMon,
  /// Week number in the ISO week date (FW=PW=2).
  IsoWeek,
  /// Day of the week, where Sunday = 0 and Saturday = 6 (FW=PW=1).
  NumDaysFromSun,
  /// Day of the week, where Monday = 1 and Sunday = 7 (FW=PW=1).
  WeekdayFromMon,
  /// Day of the year (FW=PW=3).
  Ordinal,
  /// Hour number in the 24-hour clocks (FW=PW=2).
  Hour,
  /// Hour number in the 12-hour clocks (FW=PW=2).
  Hour12,
  /// The number of minutes since the last whole hour (FW=PW=2).
  Minute,
  /// The number of seconds since the last whole minute (FW=PW=2).
  Second,
  /// The number of nanoseconds since the last whole second (FW=PW=9).
  /// Note that this is *not* left-aligned;
  /// see also [`Fixed::Nanosecond`](./enum.Fixed.html#variant.Nanosecond).
  Nanosecond,
  /// The number of non-leap seconds since the midnight UTC on January 1, 1970 (FW=1, PW=∞).
  /// For formatting, it assumes UTC upon the absence of time zone offset.
  Timestamp,

  /// Internal uses only.
  ///
  /// This item exists so that one can add additional internal-only formatting
  /// without breaking major compatibility (as enum variants cannot be selectively private).
  Internal(InternalNumeric),
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  Numeric;
  Self::Year => "Year";
  Self::YearDiv100 => "YearDiv100";
  Self::YearMod100 => "YearMod100";
  Self::IsoYear => "IsoYear";
  Self::IsoYearDiv100 => "IsoYearDiv100";
  Self::IsoYearMod100 => "IsoYearMod100";
  Self::Quarter => "Quarter";
  Self::Month => "Month";
  Self::Day => "Day";
  Self::WeekFromSun => "WeekFromSun";
  Self::WeekFromMon => "WeekFromMon";
  Self::IsoWeek => "IsoWeek";
  Self::NumDaysFromSun => "NumDaysFromSun";
  Self::WeekdayFromMon => "WeekdayFromMon";
  Self::Ordinal => "Ordinal";
  Self::Hour => "Hour";
  Self::Hour12 => "Hour12";
  Self::Minute => "Minute";
  Self::Second => "Second";
  Self::Nanosecond => "Nanosecond";
  Self::Timestamp => "Timestamp";
  Self::Internal(ref reserved) => "Internal({=?})", reserved;
}

/// An opaque type representing numeric item types for internal uses only.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct InternalNumeric {
  /// Uninhabited payload reserved for internal numeric directives.
  reserved: Infallible,
}

#[cfg(feature = "defmt")]
impl defmt::Format for InternalNumeric {
  fn format(&self, _: defmt::Formatter<'_>) {
    match self.reserved {}
  }
}

/// Fixed-format item types.
///
/// They have their own rules of formatting and parsing.
/// Otherwise noted, they print in the specified cases but parse case-insensitively.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Fixed {
  /// Abbreviated month names.
  ///
  /// Prints a three-letter-long name in the title case, reads the same name in any case.
  ShortMonthName,
  /// Full month names.
  ///
  /// Prints a full name in the title case, reads either a short or full name in any case.
  LongMonthName,
  /// Abbreviated day of the week names.
  ///
  /// Prints a three-letter-long name in the title case, reads the same name in any case.
  ShortWeekdayName,
  /// Full day of the week names.
  ///
  /// Prints a full name in the title case, reads either a short or full name in any case.
  LongWeekdayName,
  /// AM/PM.
  ///
  /// Prints in lower case, reads in any case.
  LowerAmPm,
  /// AM/PM.
  ///
  /// Prints in upper case, reads in any case.
  UpperAmPm,
  /// An optional dot plus one or more digits for left-aligned nanoseconds.
  /// May print nothing, 3, 6 or 9 digits according to the available accuracy.
  /// See also [`Numeric::Nanosecond`](./enum.Numeric.html#variant.Nanosecond).
  Nanosecond,
  /// Same as [`Nanosecond`](#variant.Nanosecond) but the accuracy is fixed to 3.
  Nanosecond3,
  /// Same as [`Nanosecond`](#variant.Nanosecond) but the accuracy is fixed to 6.
  Nanosecond6,
  /// Same as [`Nanosecond`](#variant.Nanosecond) but the accuracy is fixed to 9.
  Nanosecond9,
  /// Timezone name.
  ///
  /// It does not support parsing, its use in the parser is an immediate failure.
  TimezoneName,
  /// Offset from the local time to UTC (`+09:00` or `-04:00` or `+00:00`).
  ///
  /// In the parser, the colon can be omitted and/or surrounded with any amount of whitespace.
  /// The offset is limited from `-24:00` to `+24:00`,
  /// which is the same as [`FixedOffset`](../offset/struct.FixedOffset.html)'s range.
  TimezoneOffsetColon,
  /// Offset from the local time to UTC with seconds (`+09:00:00` or `-04:00:00` or `+00:00:00`).
  ///
  /// In the parser, the colon can be omitted and/or surrounded with any amount of whitespace.
  /// The offset is limited from `-24:00:00` to `+24:00:00`,
  /// which is the same as [`FixedOffset`](../offset/struct.FixedOffset.html)'s range.
  TimezoneOffsetDoubleColon,
  /// Offset from the local time to UTC without minutes (`+09` or `-04` or `+00`).
  ///
  /// In the parser, the colon can be omitted and/or surrounded with any amount of whitespace.
  /// The offset is limited from `-24` to `+24`,
  /// which is the same as [`FixedOffset`](../offset/struct.FixedOffset.html)'s range.
  TimezoneOffsetTripleColon,
  /// Offset from the local time to UTC (`+09:00` or `-04:00` or `Z`).
  ///
  /// In the parser, the colon can be omitted and/or surrounded with any amount of whitespace,
  /// and `Z` can be either in upper case or in lower case.
  /// The offset is limited from `-24:00` to `+24:00`,
  /// which is the same as [`FixedOffset`](../offset/struct.FixedOffset.html)'s range.
  TimezoneOffsetColonZ,
  /// Same as [`TimezoneOffsetColon`](#variant.TimezoneOffsetColon) but prints no colon.
  /// Parsing allows an optional colon.
  TimezoneOffset,
  /// Same as [`TimezoneOffsetColonZ`](#variant.TimezoneOffsetColonZ) but prints no colon.
  /// Parsing allows an optional colon.
  TimezoneOffsetZ,
  /// RFC 2822 date and time syntax. Commonly used for email and MIME date and time.
  RFC2822,
  /// RFC 3339 & ISO 8601 date and time syntax.
  RFC3339,

  /// Internal uses only.
  ///
  /// This item exists so that one can add additional internal-only formatting
  /// without breaking major compatibility (as enum variants cannot be selectively private).
  Internal(InternalFixed),
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  Fixed;
  Self::ShortMonthName => "ShortMonthName";
  Self::LongMonthName => "LongMonthName";
  Self::ShortWeekdayName => "ShortWeekdayName";
  Self::LongWeekdayName => "LongWeekdayName";
  Self::LowerAmPm => "LowerAmPm";
  Self::UpperAmPm => "UpperAmPm";
  Self::Nanosecond => "Nanosecond";
  Self::Nanosecond3 => "Nanosecond3";
  Self::Nanosecond6 => "Nanosecond6";
  Self::Nanosecond9 => "Nanosecond9";
  Self::TimezoneName => "TimezoneName";
  Self::TimezoneOffsetColon => "TimezoneOffsetColon";
  Self::TimezoneOffsetDoubleColon => "TimezoneOffsetDoubleColon";
  Self::TimezoneOffsetTripleColon => "TimezoneOffsetTripleColon";
  Self::TimezoneOffsetColonZ => "TimezoneOffsetColonZ";
  Self::TimezoneOffset => "TimezoneOffset";
  Self::TimezoneOffsetZ => "TimezoneOffsetZ";
  Self::RFC2822 => "RFC2822";
  Self::RFC3339 => "RFC3339";
  Self::Internal(ref detail) => "Internal({=?})", detail;
}

/// An opaque type representing fixed-format item types for internal uses only.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InternalFixed {
  /// Private directive selected by the lexer.
  kind: InternalInternal,
}

#[cfg(feature = "defmt")]
crate::defmt_fields!(InternalFixed, "InternalFixed {{ kind: {:?} }}", kind);

/// Fixed directives with an internal representation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum InternalInternal {
  /// Parse a [`Fixed::TimezoneOffsetColonZ`] with optional minutes, per [ISO 8601][iso8601].
  /// Formatting this directive returns `fmt::Error`.
  ///
  /// [iso8601]: https://en.wikipedia.org/wiki/ISO_8601#Time_offsets_from_UTC
  TimezoneOffsetPermissive,
  /// Same as [`Nanosecond`](#variant.Nanosecond) but the accuracy is fixed to 3 and there is no
  /// leading dot.
  Nanosecond3NoDot,
  /// Same as [`Nanosecond`](#variant.Nanosecond) but the accuracy is fixed to 6 and there is no
  /// leading dot.
  Nanosecond6NoDot,
  /// Same as [`Nanosecond`](#variant.Nanosecond) but the accuracy is fixed to 9 and there is no
  /// leading dot.
  Nanosecond9NoDot,
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  InternalInternal;
  Self::TimezoneOffsetPermissive => "TimezoneOffsetPermissive";
  Self::Nanosecond3NoDot => "Nanosecond3NoDot";
  Self::Nanosecond6NoDot => "Nanosecond6NoDot";
  Self::Nanosecond9NoDot => "Nanosecond9NoDot";
}

/// Type for specifying the format of UTC offsets.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct OffsetFormat {
  /// See `OffsetPrecision`.
  pub precision:  OffsetPrecision,
  /// Separator between hours, minutes and seconds.
  pub colons:     Colons,
  /// Represent `+00:00` as `Z`.
  pub allow_zulu: bool,
  /// Pad the hour value to two digits.
  pub padding:    Pad,
}

#[cfg(feature = "defmt")]
crate::defmt_fields!(
  OffsetFormat,
  "OffsetFormat {{ precision: {:?}, colons: {:?}, allow_zulu: {=bool:?}, padding: {:?} }}",
  precision,
  colons,
  allow_zulu,
  padding,
);

/// The precision of an offset from UTC formatting item.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum OffsetPrecision {
  /// Format offset from UTC as only hours. Not recommended, it is not uncommon for timezones to
  /// have an offset of 30 minutes, 15 minutes, etc.
  /// Any minutes and seconds get truncated.
  Hours,
  /// Format offset from UTC as hours and minutes.
  /// Any seconds will be rounded to the nearest minute.
  Minutes,
  /// Format offset from UTC as hours, minutes and seconds.
  Seconds,
  /// Format offset from UTC as hours, and optionally with minutes.
  /// Any seconds will be rounded to the nearest minute.
  OptionalMinutes,
  /// Format offset from UTC as hours and minutes, and optionally seconds.
  OptionalSeconds,
  /// Format offset from UTC as hours and optionally minutes and seconds.
  OptionalMinutesAndSeconds,
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  OffsetPrecision;
  Self::Hours => "Hours";
  Self::Minutes => "Minutes";
  Self::Seconds => "Seconds";
  Self::OptionalMinutes => "OptionalMinutes";
  Self::OptionalSeconds => "OptionalSeconds";
  Self::OptionalMinutesAndSeconds => "OptionalMinutesAndSeconds";
}

/// The separator between hours and minutes in an offset.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum Colons {
  /// No separator
  None,
  /// Colon (`:`) as separator
  Colon,
  /// No separator when formatting, colon allowed when parsing.
  Maybe,
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  Colons;
  Self::None => "None";
  Self::Colon => "Colon";
  Self::Maybe => "Maybe";
}

/// A single formatting item. This is used for both formatting and parsing.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Item<'a> {
  /// A literally printed and parsed text.
  Literal(&'a str),
  /// Same as `Literal` but with the string owned by the item.
  #[cfg(feature = "alloc")]
  OwnedLiteral(Box<str>),
  /// Whitespace. Prints literally but reads zero or more whitespace.
  Space(&'a str),
  /// Same as `Space` but with the string owned by the item.
  #[cfg(feature = "alloc")]
  OwnedSpace(Box<str>),
  /// Numeric item. Can be optionally padded to the maximal length (if any) when formatting;
  /// the parser simply ignores any padded whitespace and zeroes.
  Numeric(Numeric, Pad),
  /// Fixed-format item.
  Fixed(Fixed),
  /// Issues a formatting error. Used to signal an invalid format string.
  Error,
}

#[cfg(feature = "defmt")]
impl defmt::Format for Item<'_> {
  fn format(&self, f: defmt::Formatter<'_>) {
    match *self {
      Item::Literal(ref literal) => defmt::write!(f, "Literal {{ {} }}", literal),
      #[cfg(feature = "alloc")]
      Item::OwnedLiteral(ref literal) => defmt::write!(f, "OwnedLiteral {{ {=str} }}", literal.as_ref()),
      Item::Space(ref space) => defmt::write!(f, "Space {{ {}  }}", space),
      #[cfg(feature = "alloc")]
      Item::OwnedSpace(ref space) => defmt::write!(f, "OwnedSpace {{ {=str} }}", space.as_ref()),
      Item::Numeric(ref numeric, ref padding) => defmt::write!(f, "Numeric {{ {}, {} }}", numeric, padding),
      Item::Fixed(ref fixed) => defmt::write!(f, "Fixed {{ {}  }}", fixed),
      Item::Error => defmt::write!(f, "Error"),
    }
  }
}

/// Construct an unpadded numeric directive.
const fn num(numeric: Numeric) -> Item<'static> {
  Item::Numeric(numeric, Pad::None)
}

/// Construct a numeric directive padded with leading zeros.
const fn num0(numeric: Numeric) -> Item<'static> {
  Item::Numeric(numeric, Pad::Zero)
}

/// Construct a numeric directive padded with leading spaces.
const fn nums(numeric: Numeric) -> Item<'static> {
  Item::Numeric(numeric, Pad::Space)
}

/// Construct a fixed directive.
const fn fixed(fixed: Fixed) -> Item<'static> {
  Item::Fixed(fixed)
}

/// Wrap a private fixed directive for use by the lexer.
const fn internal_fixed(specifier: InternalInternal) -> Item<'static> {
  Item::Fixed(Fixed::Internal(InternalFixed {
    kind: specifier
  }))
}

impl Item<'_> {
  /// Convert items that contain a reference to the format string into an owned variant.
  #[cfg(any(feature = "alloc", feature = "std"))]
  #[must_use]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes ownership conversion for callers caching directives after their source pattern is dropped"
  )]
  pub fn into_owned(self) -> Item<'static> {
    match self {
      Item::Literal(literal) => Item::OwnedLiteral(Box::from(literal)),
      Item::Space(whitespace) => Item::OwnedSpace(Box::from(whitespace)),
      Item::Numeric(n, padding) => Item::Numeric(n, padding),
      Item::Fixed(f) => Item::Fixed(f),
      Item::OwnedLiteral(literal) => Item::OwnedLiteral(literal),
      Item::OwnedSpace(whitespace) => Item::OwnedSpace(whitespace),
      Item::Error => Item::Error,
    }
  }
}

/// An error from the `parse` function.
#[derive(Debug, Clone, PartialEq, Eq, Copy, Hash)]
pub struct ParseError(ParseErrorKind);

#[cfg(feature = "defmt")]
crate::defmt_fields!(ParseError, "ParseError({=?})", 0);

impl From<TryFromIntError> for ParseError {
  fn from(_: TryFromIntError) -> Self {
    OUT_OF_RANGE
  }
}

/// Failure parsing calendar fields or looking up the timezone applied to a known UTC instant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ZonedParseError<OffsetError> {
  /// Input syntax, range or consistency prevented a unique calendar reading.
  Fields(ParseError),
  /// The timezone could not supply rules at the requested instant.
  Offset {
    /// UTC instant supplied to the timezone lookup.
    instant: DateTime<crate::Utc>,
    /// Error returned by the timezone itself.
    source:  OffsetError,
  },
}

impl<OffsetError> From<ParseError> for ZonedParseError<OffsetError> {
  fn from(error: ParseError) -> Self {
    Self::Fields(error)
  }
}

impl<OffsetError: fmt::Display> fmt::Display for ZonedParseError<OffsetError> {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      Self::Fields(ref error) => fmt::Display::fmt(error, formatter),
      Self::Offset {
        ref instant,
        ref source,
      } => write!(formatter, "timezone lookup at {instant} failed: {source}"),
    }
  }
}

#[cfg(any(feature = "std", feature = "core-error"))]
impl<OffsetError: Error + 'static> Error for ZonedParseError<OffsetError> {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    match *self {
      Self::Fields(ref error) => Some(error),
      Self::Offset {
        ref source, ..
      } => Some(source),
    }
  }
}

impl ParseError {
  /// The category of parse error
  #[must_use]
  pub const fn kind(self) -> ParseErrorKind {
    self.0
  }
}

/// The category of parse error
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Copy, Hash)]
pub enum ParseErrorKind {
  /// Given field is out of permitted range.
  OutOfRange,

  /// There is no possible date and time value with given set of fields.
  ///
  /// This does not include the out-of-range conditions, which are trivially invalid.
  /// It includes the case that there are one or more fields that are inconsistent to each other.
  Impossible,

  /// Given set of fields is not enough to make a requested date and time value.
  ///
  /// Note that there *may* be a case that given fields constrain the possible values so much
  /// that there is a unique possible value. Chrono only tries to be correct for
  /// most useful sets of fields however, as such constraint solving can be expensive.
  NotEnough,

  /// The input string has some invalid character sequence for given formatting items.
  Invalid,

  /// The input string has been prematurely ended.
  TooShort,

  /// All formatting items have been read but there is a remaining input.
  TooLong,

  /// There was an error on the formatting string, or there were non-supported formatting items.
  BadFormat,
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  ParseErrorKind;
  Self::OutOfRange => "OutOfRange";
  Self::Impossible => "Impossible";
  Self::NotEnough => "NotEnough";
  Self::Invalid => "Invalid";
  Self::TooShort => "TooShort";
  Self::TooLong => "TooLong";
  Self::BadFormat => "BadFormat";
}

/// Same as `Result<T, ParseError>`.
pub type ParseResult<T> = Result<T, ParseError>;

impl fmt::Display for ParseError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self.0 {
      ParseErrorKind::OutOfRange => write!(f, "input is out of range"),
      ParseErrorKind::Impossible => write!(f, "no possible date and time matching input"),
      ParseErrorKind::NotEnough => write!(f, "input is not enough for unique date and time"),
      ParseErrorKind::Invalid => write!(f, "input contains invalid characters"),
      ParseErrorKind::TooShort => write!(f, "premature end of input"),
      ParseErrorKind::TooLong => write!(f, "trailing input"),
      ParseErrorKind::BadFormat => write!(f, "bad or unsupported format string"),
    }
  }
}

#[cfg(any(feature = "core-error", feature = "std"))]
impl Error for ParseError {
  fn description(&self) -> &'static str {
    "parser error, see to_string() for details"
  }
}

/// The parsed number does not fit the calendar field or its storage type.
// to be used in this module and submodules
pub(crate) const OUT_OF_RANGE: ParseError = ParseError(ParseErrorKind::OutOfRange);
/// Two supplied calendar or timezone fields contradict each other.
pub(crate) const IMPOSSIBLE: ParseError = ParseError(ParseErrorKind::Impossible);
/// The supplied fields are insufficient to determine a unique reading.
const NOT_ENOUGH: ParseError = ParseError(ParseErrorKind::NotEnough);
/// The input does not match the directive's syntax.
const INVALID: ParseError = ParseError(ParseErrorKind::Invalid);
/// Input ended before the required field was complete.
const TOO_SHORT: ParseError = ParseError(ParseErrorKind::TooShort);
/// Unconsumed input remains after the complete format.
pub(crate) const TOO_LONG: ParseError = ParseError(ParseErrorKind::TooLong);
/// The requested format contains an unsupported directive.
const BAD_FORMAT: ParseError = ParseError(ParseErrorKind::BadFormat);

/// Parsing a `str` into a `FixedOffset` uses the format [`%z`](crate::format::strftime).
impl FromStr for FixedOffset {
  type Err = ParseError;

  fn from_str(input: &str) -> Result<Self, Self::Err> {
    let (_, offset) = scan::OffsetSyntax::Numeric.scan(input)?;
    Self::east_opt(offset).ok_or(OUT_OF_RANGE)
  }
}

/// Parsing a `str` into a `Weekday` uses the format [`%A`](./format/strftime/index.html).
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::Weekday;
/// use strict_test_support::ensure_that;
///
/// ensure_that(
///   ["Sunday", "any day"].map(str::parse::<Weekday>),
///   "weekday names and invalid input",
///   |[valid, invalid]| valid == &Ok(Weekday::Sun) && invalid.is_err(),
/// )
/// .map(drop)
/// # }
/// ```
///
/// The parsing is case-insensitive.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::Weekday;
/// strict_test_support::ensure_eq("mON".parse::<Weekday>(), Ok(Weekday::Mon), "mixed case").map(drop)
/// # }
/// ```
///
/// Only the shortest form (e.g. `sun`) and the longest form (e.g. `sunday`) is accepted.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::Weekday;
/// strict_test_support::ensure_that("thurs".parse::<Weekday>(), "partial name", Result::is_err)
///   .map(drop)
/// # }
/// ```
impl FromStr for Weekday {
  type Err = ParseWeekdayError;

  fn from_str(input: &str) -> Result<Self, Self::Err> {
    complete_calendar_name(input, scan::short_or_long_weekday, ParseWeekdayError)
  }
}

/// Parsing a `str` into a `Month` uses the format [`%B`](./format/strftime/index.html).
///
/// # Example
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// use chrono::Month;
/// use strict_test_support::ensure_that;
///
/// ensure_that(
///   ["January", "any day"].map(str::parse::<Month>),
///   "month names and invalid input",
///   |[valid, invalid]| valid == &Ok(Month::January) && invalid.is_err(),
/// )
/// .map(drop)
/// # }
/// ```
///
/// The parsing is case-insensitive.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::Month;
/// strict_test_support::ensure_eq(
///   "fEbruARy".parse::<Month>(),
///   Ok(Month::February),
///   "mixed case",
/// )
/// .map(drop)
/// # }
/// ```
///
/// Only the shortest form (e.g. `jan`) and the longest form (e.g. `january`) is accepted.
///
/// ```
/// # fn main() -> impl std::process::Termination {
/// # use chrono::Month;
/// strict_test_support::ensure_that(
///   ["septem", "Augustin"].map(str::parse::<Month>),
///   "partial and extended names",
///   |readings| readings.iter().all(Result::is_err),
/// )
/// .map(drop)
/// # }
/// ```
impl FromStr for Month {
  type Err = ParseMonthError;

  fn from_str(input: &str) -> Result<Self, Self::Err> {
    complete_calendar_name(input, scan::short_or_long_month, ParseMonthError)
  }
}

/// A standalone name must consume the complete input, even when the shared scanner accepts
/// an abbreviation followed by a suffix for another directive.
fn complete_calendar_name<Calendar, Failure>(
  input: &str,
  scan: impl FnOnce(&str) -> ParseResult<(&str, Calendar)>,
  error: Failure,
) -> Result<Calendar, Failure> {
  if let Ok(("", calendar_entry)) = scan(input) {
    Ok(calendar_entry)
  } else {
    Err(error)
  }
}

#[cfg(test)]
mod tests {
  use super::DisplayReading;
  use super::ParseError;
  use super::ParseErrorKind;
  use crate::NaiveDate;

  /// The source and pattern, the parser's original result, and the user-facing diagnostic.
  type ParseDiagnostic = (&'static str, &'static str, Result<NaiveDate, ParseError>, Option<DisplayReading>);

  #[test]
  fn date_parse_diagnostics_distinguish_input_errors_from_pattern_errors() -> crate::PredicateTest<[ParseDiagnostic; 5]> {
    let cases = [
      ("2024-13-01", "%Y-%m-%d", ParseErrorKind::OutOfRange, "input is out of range"),
      (
        "2024",
        "%Y",
        ParseErrorKind::NotEnough,
        "input is not enough for unique date and time",
      ),
      ("2024-02-", "%Y-%m-%d", ParseErrorKind::TooShort, "premature end of input"),
      ("2024-02-29z", "%Y-%m-%d", ParseErrorKind::TooLong, "trailing input"),
      (
        "2024-02-29",
        "%Y-%m-%!",
        ParseErrorKind::BadFormat,
        "bad or unsupported format string",
      ),
    ];
    let diagnostics = cases.map(|(source, pattern, ..)| {
      let parsed = NaiveDate::parse_from_str(source, pattern);
      (source, pattern, parsed, parsed.as_ref().err().map(DisplayReading::record))
    });
    strict_test_support::ensure_that(diagnostics, "a caller can distinguish and report each rejected date", |records| {
      records
        .iter()
        .zip(cases)
        .all(|(&(_, _, parsed, ref reading), (_, _, category, text))| {
          parsed.is_err_and(|failure| failure.kind() == category) && reading.as_ref().is_some_and(|rendered| rendered.matches(text))
        })
    })
    .map(drop)
    .map_err(Box::new)
  }
}
