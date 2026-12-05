// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! Date and time formatting routines.

use core::fmt;
use core::fmt::Write;

#[cfg(feature = "alloc")]
pub use delayed::DelayedFormat;

/// Item-by-item rendering and the adapter for formatting an entire calendar string.
#[cfg(feature = "alloc")]
mod delayed {
  #[cfg(not(any(feature = "std", test)))]
  use alloc::string::String;
  #[cfg(not(any(feature = "std", test)))]
  use alloc::string::ToString as _;
  use core::borrow::Borrow;
  use core::fmt;
  use core::fmt::Display;
  use core::fmt::Write;

  use super::SecondsFormat;
  use super::calendar_name;
  use crate::Datelike as _;
  use crate::FixedOffset;
  use crate::NaiveDate;
  use crate::NaiveTime;
  use crate::Timelike as _;
  use crate::Weekday;
  use crate::format::Colons;
  use crate::format::Fixed;
  use crate::format::InternalInternal;
  use crate::format::Item;
  use crate::format::Numeric;
  use crate::format::OffsetFormat;
  use crate::format::OffsetPrecision;
  use crate::format::Pad;
  use crate::format::locales::Locale;
  use crate::format::locales::am_pm;
  use crate::format::locales::decimal_point;
  use crate::format::locales::default_locale;
  use crate::format::locales::long_months;
  use crate::format::locales::long_weekdays;
  use crate::format::locales::short_months;
  use crate::format::locales::short_weekdays;
  use crate::format::write_rfc2822;
  use crate::format::write_rfc3339;
  use crate::offset::Offset;

  /// A date or time together with the directives that will render it.
  ///
  /// The formatting methods on [`NaiveDate`], [`NaiveTime`], and [`crate::NaiveDateTime`]
  /// produce this value without rendering the directives. Use [`Self::write_to`] to write
  /// directly into an existing buffer and handle invalid directives, missing fields, and
  /// writer failures. Its [`Display`] implementation renders into an intermediate string
  /// so that the formatting machinery can apply width, fill, and alignment to the complete
  /// output. Each render clones the directive iterator so the same value can be rendered again.
  ///
  /// # Examples
  ///
  /// Create the directives with [`StrftimeItems`](crate::format::StrftimeItems) when you want to pass
  /// formatting items. The corresponding `format_with_pattern` methods accept the pattern
  /// string directly. Each type supplies the fields it actually holds: a date supplies
  /// calendar fields, a time supplies clock fields, and a date-time supplies both.
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use core::fmt::Write as _;
  /// use core::fmt::{
  ///   self,
  /// };
  ///
  /// use chrono::NaiveDate;
  /// use chrono::NaiveTime;
  /// use chrono::format::DelayedFormat;
  /// use chrono::format::StrftimeItems;
  ///
  /// let day = NaiveDate::from_ymd_opt(2015, 9, 5);
  /// let clock = NaiveTime::from_hms_nano_opt(23, 56, 4, 12_345_678);
  /// let datetime = day.and_then(|date| date.and_hms_opt(23, 56, 4));
  ///
  /// let render = |items: DelayedFormat<StrftimeItems<'_>>,
  ///               pattern: DelayedFormat<StrftimeItems<'_>>| {
  ///   let mut via_display = String::new();
  ///   let mut via_writer = String::new();
  ///   let displayed = write!(&mut via_display, "{items}");
  ///   let written = pattern.write_to(&mut via_writer);
  ///   [(displayed, via_display), (written, via_writer)]
  /// };
  ///
  /// let date_pattern = "%Y-%m-%d";
  /// let time_pattern = "%H:%M:%S";
  /// let datetime_pattern = "%Y-%m-%d %H:%M:%S";
  /// let common = [
  ///   day.map(|value| {
  ///     render(
  ///       value.format_with_items(StrftimeItems::new(date_pattern)),
  ///       value.format_with_pattern(date_pattern),
  ///     )
  ///   }),
  ///   clock.map(|value| {
  ///     render(
  ///       value.format_with_items(StrftimeItems::new(time_pattern)),
  ///       value.format_with_pattern(time_pattern),
  ///     )
  ///   }),
  ///   datetime.map(|value| {
  ///     render(
  ///       value.format_with_items(StrftimeItems::new(datetime_pattern)),
  ///       value.format_with_pattern(datetime_pattern),
  ///     )
  ///   }),
  /// ];
  ///
  /// let alternative = |format: DelayedFormat<StrftimeItems<'_>>| {
  ///   let mut text = String::new();
  ///   let written = format.write_to(&mut text);
  ///   (written, text)
  /// };
  /// let additional = [
  ///   day.map(|value| alternative(value.format_with_pattern("%A, %-d %B, %C%y"))),
  ///   clock.map(|value| alternative(value.format_with_pattern("%H:%M:%S%.6f"))),
  ///   clock.map(|value| alternative(value.format_with_pattern("%-I:%M %p"))),
  ///   datetime.map(|value| alternative(value.format_with_pattern("around %l %p on %b %-d"))),
  /// ];
  /// let rendered = |text: &str| -> (fmt::Result, String) { (Ok(()), text.to_owned()) };
  /// strict_test_support::ensure_eq(
  ///   (common, additional),
  ///   (
  ///     ["2015-09-05", "23:56:04", "2015-09-05 23:56:04"].map(|text| Some([text; 2].map(rendered))),
  ///     [
  ///       "Saturday, 5 September, 2015", "23:56:04.012345", "11:56 PM", "around 11 PM on Sep 5",
  ///     ]
  ///     .map(|text| Some(rendered(text))),
  ///   ),
  ///   "directives render the date, clock time, and combined fields through either writer interface",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[derive(Debug)]
  pub struct DelayedFormat<I> {
    /// The date view, if any.
    date:   Option<NaiveDate>,
    /// The time view, if any.
    time:   Option<NaiveTime>,
    /// The name and local-to-UTC difference for the offset (timezone), if any.
    off:    Option<(String, FixedOffset)>,
    /// An iterator returning formatting items.
    items:  I,
    /// Locale used for text.
    /// ZST if the `unstable-locales` feature is not enabled.
    locale: Locale,
  }
  impl<'a, I: Iterator<Item = B> + Clone, B: Borrow<Item<'a>>> DelayedFormat<I> {
    /// Makes a new `DelayedFormat` from calendar fields in the default locale.
    #[must_use]
    pub const fn new(calendar_day: Option<NaiveDate>, time: Option<NaiveTime>, items: I) -> Self {
      Self::from_fields(calendar_day, time, items, default_locale())
    }

    /// Hold the calendar fields, locale and directives until the caller supplies a writer.
    #[allow(
      clippy::single_call_fn,
      reason = "keeps default and feature-gated localized constructors on the same delayed-format initialization"
    )]
    const fn from_fields(calendar_day: Option<NaiveDate>, time: Option<NaiveTime>, items: I, locale: Locale) -> Self {
      Self {
        date: calendar_day,
        time,
        off: None,
        items,
        locale,
      }
    }

    /// Retain both the displayed offset name and the numeric displacement for timezone directives.
    fn with_offset(mut self, offset: &(impl Offset + Display)) -> Self {
      self.off = Some((offset.to_string(), offset.fix()));
      self
    }

    /// Format local date and time with a UTC offset.
    #[must_use]
    #[allow(
      clippy::single_call_fn,
      reason = "exposes delayed formatting with a timezone offset for callers constructing their own directive iterators"
    )]
    pub fn new_with_offset<Off: Offset + Display>(
      calendar_day: Option<NaiveDate>,
      time: Option<NaiveTime>,
      offset: &Off,
      items: I,
    ) -> Self {
      Self::new(calendar_day, time, items).with_offset(offset)
    }

    /// Format local date and time using the supplied locale.
    #[cfg(feature = "unstable-locales")]
    #[must_use]
    pub const fn new_with_locale(calendar_day: Option<NaiveDate>, time: Option<NaiveTime>, items: I, locale: Locale) -> Self {
      Self::from_fields(calendar_day, time, items, locale)
    }

    /// Format local date and time with the supplied UTC offset and locale.
    #[cfg(feature = "unstable-locales")]
    #[must_use]
    #[allow(
      clippy::single_call_fn,
      reason = "exposes delayed formatting with both a chosen locale and a timezone offset for independently supplied calendar fields"
    )]
    pub fn new_with_offset_and_locale<Off: Offset + Display>(
      calendar_day: Option<NaiveDate>,
      time: Option<NaiveTime>,
      offset: &Off,
      items: I,
      locale: Locale,
    ) -> Self {
      Self::new_with_locale(calendar_day, time, items, locale).with_offset(offset)
    }

    /// Writes the directives to a `core::fmt::Write` buffer without constructing an
    /// intermediate string for alignment or padding the complete result.
    ///
    /// # Errors
    ///
    /// Returns `core::fmt::Error` if a directive is invalid, a required field is absent,
    /// a field cannot be represented by its directive, or the writer rejects the output.
    /// The writer may already contain the output of preceding directives.
    ///
    /// # Example
    /// ### Writing to a String
    /// ```
    /// # fn main() -> impl std::process::Termination {
    /// let instant = chrono::DateTime::from_timestamp(1_643_723_400, 123_456_789);
    /// let mut buffer = String::new();
    /// let written = instant
    ///   .map(|datetime| datetime.format_with_pattern("%Y-%m-%d %H:%M:%S%.9f").write_to(&mut buffer));
    /// strict_test_support::ensure_eq(
    ///   (written, buffer),
    ///   (Some(Ok(())), String::from("2022-02-01 13:50:00.123456789")),
    ///   "the writer receives the full fractional precision",
    /// )
    /// .map(drop)
    /// # }
    /// ```
    pub fn write_to(&self, writer: &mut (impl Write + ?Sized)) -> fmt::Result {
      for directive in self.items.clone() {
        match *directive.borrow() {
          Item::Literal(text) | Item::Space(text) => writer.write_str(text),
          Item::OwnedLiteral(ref text) | Item::OwnedSpace(ref text) => writer.write_str(text),
          Item::Numeric(ref spec, pad) => self.format_numeric(writer, spec, pad),
          Item::Fixed(ref spec) => self.format_fixed(writer, spec),
          Item::Error => Err(fmt::Error),
        }?;
      }
      Ok(())
    }
    /// Write the locale's morning or afternoon designator in the requested case.
    fn write_meridiem(&self, writer: &mut (impl Write + ?Sized), lowercase: bool) -> fmt::Result {
      let time = self.time.ok_or(fmt::Error)?;
      let label = calendar_name(am_pm(self.locale), u32::from(time.hour12().0))?;
      if lowercase {
        label
          .chars()
          .flat_map(char::to_lowercase)
          .try_for_each(|letter| writer.write_char(letter))
      } else {
        writer.write_str(label)
      }
    }
    /// Resolve each format field in its native range, then write it with the requested minimum
    /// width.
    fn format_numeric(&self, writer: &mut (impl Write + ?Sized), field: &Numeric, pad: Pad) -> fmt::Result {
      let (number, width) = self.numeric_value(field).ok_or(fmt::Error)?;
      if matches!(field, Numeric::Year | Numeric::IsoYear) && !(0..10_000).contains(&number) {
        let signed_width = width.saturating_add(1);
        return match pad {
          Pad::None => write!(writer, "{number:+}"),
          Pad::Zero => write!(writer, "{number:+0signed_width$}"),
          Pad::Space => write!(writer, "{number:+signed_width$}"),
        };
      }
      match pad {
        Pad::None => write!(writer, "{number}"),
        Pad::Zero => write!(writer, "{number:0width$}"),
        Pad::Space => write!(writer, "{number:width$}"),
      }
    }
    /// Resolve the value and minimum width from exactly the fields required by the directive.
    fn numeric_value(&self, field: &Numeric) -> Option<(i64, usize)> {
      let calendar = |project: fn(NaiveDate) -> i64, width| self.date.map(|day| (project(day), width));
      let clock = |project: fn(NaiveTime) -> i64, width| self.time.map(|time| (project(time), width));
      match *field {
        Numeric::Year => calendar(|day| i64::from(day.year()), 4),
        Numeric::IsoYear => calendar(|day| i64::from(day.iso_week().year()), 4),
        Numeric::YearDiv100 => calendar(|day| i64::from(day.year().div_euclid(100)), 2),
        Numeric::YearMod100 => calendar(|day| i64::from(day.year().rem_euclid(100)), 2),
        Numeric::IsoYearDiv100 => calendar(|day| i64::from(day.iso_week().year().div_euclid(100)), 2),
        Numeric::IsoYearMod100 => calendar(|day| i64::from(day.iso_week().year().rem_euclid(100)), 2),
        Numeric::Quarter => calendar(|day| i64::from(day.quarter()), 1),
        Numeric::Month => calendar(|day| i64::from(day.month()), 2),
        Numeric::Day => calendar(|day| i64::from(day.day()), 2),
        Numeric::WeekFromSun => calendar(|day| i64::from(day.weeks_from(Weekday::Sun)), 2),
        Numeric::WeekFromMon => calendar(|day| i64::from(day.weeks_from(Weekday::Mon)), 2),
        Numeric::IsoWeek => calendar(|day| i64::from(day.iso_week().week()), 2),
        Numeric::NumDaysFromSun => calendar(|day| i64::from(day.weekday().num_days_from_sunday()), 1),
        Numeric::WeekdayFromMon => calendar(|day| i64::from(day.weekday().number_from_monday()), 1),
        Numeric::Ordinal => calendar(|day| i64::from(day.ordinal()), 3),
        Numeric::Hour => clock(|time| i64::from(time.hour()), 2),
        Numeric::Hour12 => clock(|time| i64::from(time.hour12().1), 2),
        Numeric::Minute => clock(|time| i64::from(time.minute()), 2),
        Numeric::Second => clock(|time| i64::from(time.display_parts().2), 2),
        Numeric::Nanosecond => clock(|time| i64::from(time.display_parts().3), 9),
        Numeric::Timestamp => {
          let displacement = self.off.as_ref().map_or(0, |offset| i64::from(offset.1.local_minus_utc()));
          let timestamp = self
            .date?
            .and_time(self.time?)
            .and_utc()
            .timestamp()
            .checked_sub(displacement)?;
          Some((timestamp, 9))
        }
        Numeric::Internal(ref internal) => match internal.reserved {},
      }
    }
    /// Render names, offsets, fractional seconds, and complete timestamps using their required
    /// components.
    fn format_fixed<Writer: Write + ?Sized>(&self, writer: &mut Writer, field: &Fixed) -> fmt::Result {
      let calendar_day = || self.date.ok_or(fmt::Error);
      let time = || self.time.ok_or(fmt::Error);
      let zone = || self.off.as_ref().ok_or(fmt::Error);
      let timestamp = || Ok::<_, fmt::Error>((calendar_day()?.and_time(time()?), zone()?.1));
      let name = |output: &mut Writer, names, position: fn(NaiveDate) -> u32| {
        let index = position(calendar_day()?);
        output.write_str(calendar_name(names, index)?)
      };
      let weekday_index = |day: NaiveDate| day.weekday().num_days_from_sunday();
      let fraction = |output: &mut Writer, precision: SecondsFormat, separator: &str| {
        precision.write_fraction(output, separator, time()?.display_parts().3)
      };
      let internal_fraction = |output: &mut Writer, kind: &InternalInternal| {
        let precision = match *kind {
          InternalInternal::Nanosecond3NoDot => SecondsFormat::Millis,
          InternalInternal::Nanosecond6NoDot => SecondsFormat::Micros,
          InternalInternal::Nanosecond9NoDot => SecondsFormat::Nanos,
          InternalInternal::TimezoneOffsetPermissive => return Err(fmt::Error),
        };
        fraction(output, precision, "")
      };
      let offset = |output: &mut Writer, precision, colons| {
        OffsetFormat {
          precision,
          colons,
          allow_zulu: matches!(field, Fixed::TimezoneOffsetZ | Fixed::TimezoneOffsetColonZ),
          padding: Pad::Zero,
        }
        .write_offset(output, zone()?.1)
      };
      match *field {
        Fixed::ShortMonthName => name(writer, short_months(self.locale), |day| day.month0()),
        Fixed::LongMonthName => name(writer, long_months(self.locale), |day| day.month0()),
        Fixed::ShortWeekdayName => name(writer, short_weekdays(self.locale), weekday_index),
        Fixed::LongWeekdayName => name(writer, long_weekdays(self.locale), weekday_index),
        Fixed::LowerAmPm | Fixed::UpperAmPm => self.write_meridiem(writer, *field == Fixed::LowerAmPm),
        Fixed::Nanosecond => fraction(writer, SecondsFormat::AutoSi, decimal_point(self.locale)),
        Fixed::Nanosecond3 => fraction(writer, SecondsFormat::Millis, decimal_point(self.locale)),
        Fixed::Nanosecond6 => fraction(writer, SecondsFormat::Micros, decimal_point(self.locale)),
        Fixed::Nanosecond9 => fraction(writer, SecondsFormat::Nanos, decimal_point(self.locale)),
        Fixed::Internal(ref internal) => internal_fraction(writer, &internal.kind),
        Fixed::TimezoneName => writer.write_str(&zone()?.0),
        Fixed::TimezoneOffset | Fixed::TimezoneOffsetZ => offset(writer, OffsetPrecision::Minutes, Colons::Maybe),
        Fixed::TimezoneOffsetColon | Fixed::TimezoneOffsetColonZ => offset(writer, OffsetPrecision::Minutes, Colons::Colon),
        Fixed::TimezoneOffsetDoubleColon => offset(writer, OffsetPrecision::Seconds, Colons::Colon),
        Fixed::TimezoneOffsetTripleColon => offset(writer, OffsetPrecision::Hours, Colons::None),
        Fixed::RFC2822 => timestamp().and_then(|(local, zone_offset)| write_rfc2822(writer, local, zone_offset)),
        Fixed::RFC3339 => {
          timestamp().and_then(|(local, zone_offset)| write_rfc3339(writer, local, zone_offset, SecondsFormat::AutoSi, false))
        }
      }
    }
  }
  impl<'a, I: Iterator<Item = B> + Clone, B: Borrow<Item<'a>>> Display for DelayedFormat<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      let mut result = String::new();
      self.write_to(&mut result)?;
      f.pad(&result)
    }
  }
}

/// Render a signed offset for both the streaming formatter and serde's RFC 3339 writer.
#[cfg(any(feature = "alloc", feature = "serde"))]
mod offset {
  use core::fmt;
  use core::fmt::Write;

  use crate::FixedOffset;
  use crate::format::Colons;
  use crate::format::OffsetFormat;
  use crate::format::OffsetPrecision;
  use crate::format::Pad;

  impl OffsetFormat {
    /// Write a UTC displacement, retaining its sign even when rounding a negative offset to zero
    /// minutes.
    pub(in crate::format) fn write_offset(self, writer: &mut (impl Write + ?Sized), offset: FixedOffset) -> fmt::Result {
      let displacement = offset.local_minus_utc();
      if self.allow_zulu && displacement == 0 {
        return writer.write_char('Z');
      }
      let (sign, whole_hours, whole_minutes, whole_seconds) = offset.components();
      let (hours, minutes, seconds) = match self.precision {
        OffsetPrecision::Hours => (whole_hours, None, None),
        OffsetPrecision::Minutes | OffsetPrecision::OptionalMinutes => {
          // A FixedOffset can reach 23:59:59. Rounding it to 24:00 would produce a value that
          // Chrono's offset parser rejects, so cap whole-minute output at 23:59.
          let total = displacement.unsigned_abs().saturating_add(30).div_euclid(60).min(1_439);
          let remainder = total.rem_euclid(60);
          let display_minutes = self.precision == OffsetPrecision::Minutes || remainder != 0;
          (total.div_euclid(60), display_minutes.then_some(remainder), None)
        }
        OffsetPrecision::Seconds => (whole_hours, Some(whole_minutes), Some(whole_seconds)),
        OffsetPrecision::OptionalSeconds => (whole_hours, Some(whole_minutes), (whole_seconds != 0).then_some(whole_seconds)),
        OffsetPrecision::OptionalMinutesAndSeconds => (
          whole_hours,
          (whole_minutes != 0 || whole_seconds != 0).then_some(whole_minutes),
          (whole_seconds != 0).then_some(whole_seconds),
        ),
      };
      match self.padding {
        Pad::Zero => write!(writer, "{sign}{hours:02}")?,
        Pad::Space if hours < 10 => write!(writer, " {sign}{hours}")?,
        Pad::Space | Pad::None => write!(writer, "{sign}{hours}")?,
      }
      let separator = if self.colons == Colons::Colon { ":" } else { "" };
      for component in [minutes, seconds].into_iter().flatten() {
        write!(writer, "{separator}{component:02}")?;
      }
      Ok(())
    }
  }
}

/// Specific formatting options for seconds. This may be extended in the
/// future, so exhaustive matching in external code is not recommended.
///
/// Use `DateTime::to_rfc3339_opts` to select this precision for RFC 3339 output.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
#[non_exhaustive]
pub enum SecondsFormat {
  /// Format whole seconds only, with no decimal point nor subseconds.
  Secs,

  /// Write exactly three subsecond digits, as with [`crate::format::Fixed::Nanosecond3`].
  Millis,

  /// Write exactly six subsecond digits, as with [`crate::format::Fixed::Nanosecond6`].
  Micros,

  /// Write exactly nine subsecond digits, as with [`crate::format::Fixed::Nanosecond9`].
  Nanos,

  /// Select the shortest of `Secs`, `Millis`, `Micros`, or `Nanos` that preserves the
  /// fractional second, as with [`crate::format::Fixed::Nanosecond`].
  AutoSi,
}

#[cfg(feature = "defmt")]
crate::defmt_enum! {
  SecondsFormat;
  Self::Secs => "Secs";
  Self::Millis => "Millis";
  Self::Micros => "Micros";
  Self::Nanos => "Nanos";
  Self::AutoSi => "AutoSi";
}

impl SecondsFormat {
  /// Write any fractional digits and their separator, omitting both for a whole-second precision.
  pub(crate) fn write_fraction(self, writer: &mut (impl Write + ?Sized), separator: &str, nanos: u32) -> fmt::Result {
    if let Some((fraction, width)) = self.fraction(nanos) {
      write!(writer, "{separator}{fraction:0width$}")?;
    }
    Ok(())
  }

  /// Significant fraction and its decimal width, including leading zeros when required.
  pub(crate) const fn fraction(self, nanos: u32) -> Option<(u32, usize)> {
    let (divisor, width) = match self {
      Self::Secs => return None,
      Self::Millis => (1_000_000, 3),
      Self::Micros => (1_000, 6),
      Self::Nanos => (1, 9),
      Self::AutoSi => {
        if nanos == 0 {
          return None;
        }
        if nanos.is_multiple_of(1_000_000) {
          (1_000_000, 3)
        } else if nanos.is_multiple_of(1_000) {
          (1_000, 6)
        } else {
          (1, 9)
        }
      }
    };
    Some((nanos.div_euclid(divisor), width))
  }
}

/// Select a month or weekday name without indexing beyond the locale's table.
#[cfg(feature = "alloc")]
pub(super) fn calendar_name<'a>(names: &[&'a str], index: u32) -> Result<&'a str, fmt::Error> {
  crate::calendar_entry(names, index).copied().ok_or(fmt::Error)
}

#[cfg(test)]
#[cfg(feature = "alloc")]
mod tests {
  use core::fmt;

  use crate::FixedOffset;
  use crate::NaiveDate;
  use crate::NaiveTime;
  use crate::TimeZone as _;
  use crate::Utc;
  use crate::format::Colons;
  use crate::format::OffsetFormat;
  use crate::format::OffsetPrecision;
  use crate::format::Pad;
  use crate::format::StrftimeItems;
  use crate::zoned_reading;

  /// A writer that accepts complete fragments while they fit in its byte budget.
  struct LimitedWriter {
    /// Text accepted so far, including text written before an error.
    text:  String,
    /// Maximum number of UTF-8 bytes the writer can accept.
    limit: usize,
  }

  impl fmt::Write for LimitedWriter {
    fn write_str(&mut self, fragment: &str) -> fmt::Result {
      if self.text.len().saturating_add(fragment.len()) > self.limit {
        return Err(fmt::Error);
      }
      self.text.push_str(fragment);
      Ok(())
    }
  }

  /// The native result of writing one date, paired with all bytes the writer accepted.
  type DateOutput = (Option<fmt::Result>, String);

  #[test]
  fn streaming_format_preserves_the_prefix_on_failure() -> crate::ComparisonTest<[DateOutput; 3]> {
    let date = NaiveDate::from_ymd_opt(2015, 9, 5);
    let written = [("date: %Y", 10), ("date: %Y", 6), ("date: %Q", 10)].map(|(pattern, limit)| {
      let mut destination = LimitedWriter {
        text: String::new(),
        limit,
      };
      let result = date.map(|day| day.format_with_pattern(pattern).write_to(&mut destination));
      (result, destination.text)
    });
    let expected = [
      (Some(Ok(())), String::from("date: 2015")),
      (Some(Err(fmt::Error)), String::from("date: ")),
      (Some(Err(fmt::Error)), String::from("date: ")),
    ];
    strict_test_support::ensure_eq(written, expected, "a rejected directive or write preserves the accepted prefix")
      .map(drop)
      .map_err(Box::new)
  }

  /// Year, calendar date, formatter result, and documented signed-century representation.
  type CenturyCase = (i32, Option<NaiveDate>, Option<(fmt::Result, String)>, &'static str);

  #[test]
  fn centuries_preserve_the_sign_and_all_decimal_digits() -> crate::PredicateTest<[CenturyCase; 6]> {
    let cases = [
      (-101, "-2|-2|-2|99"),
      (-1, "-1|-1|-1|99"),
      (0, "00|0| 0|00"),
      (1999, "19|19|19|99"),
      (10_000, "100|100|100|00"),
      (261_001, "2610|2610|2610|01"),
    ]
    .map(|(year, expected)| {
      let calendar_day = NaiveDate::from_ymd_opt(year, 6, 1);
      let rendered = calendar_day.map(|day| {
        let mut text = String::new();
        let result = day.format_with_pattern("%C|%-C|%_C|%y").write_to(&mut text);
        (result, text)
      });
      (year, calendar_day, rendered, expected)
    });
    strict_test_support::ensure_that(cases, "centuries use signed floor division with minimum field widths", |rows| {
      rows.iter().all(|&(_, _, ref output, expected)| {
        output
          .as_ref()
          .is_some_and(|rendered| rendered.0.is_ok() && rendered.1 == expected)
      })
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// Writer output and its native formatting result.
  type Written = (String, fmt::Result);
  /// Calendar input, format string, expected spelling, and the two independent writing paths.
  type Rendered<Reading> = (Option<Reading>, &'static str, &'static str, Option<[Written; 2]>);
  /// A formatter mismatch retains the original calendar reading and both writers' output.
  type RenderFailure<Reading> = Box<strict_test_support::PredicateFailure<Rendered<Reading>>>;

  /// Exercise both streaming output and the public Display adapter on every format string.
  fn check_rendering<Reading: Copy>(
    samples: impl IntoIterator<Item = (Option<Reading>, &'static str, &'static str)>,
    formatter: impl Fn(Reading, &'static str) -> super::DelayedFormat<StrftimeItems<'static>>,
  ) -> Result<Vec<Rendered<Reading>>, RenderFailure<Reading>> {
    use core::fmt::Write as _;
    samples
      .into_iter()
      .map(|(source, pattern, expected)| {
        let outputs = source.map(|reading| {
          let display = formatter(reading, pattern);
          let mut streamed = String::new();
          let mut displayed = String::new();
          let stream_result = display.write_to(&mut streamed);
          let display_result = write!(displayed, "{display}");
          [(streamed, stream_result), (displayed, display_result)]
        });
        strict_test_support::ensure_that(
          (source, pattern, expected, outputs),
          "streamed and Display output use the expected calendar spelling",
          |&(_, _, expected_text, ref results)| {
            results
              .as_ref()
              .is_some_and(|forms| forms.iter().all(|form| form.1.is_ok() && form.0 == expected_text))
          },
        )
        .map_err(Box::new)
      })
      .collect()
  }

  #[test]
  fn test_delayed_write_to() -> Result<(), RenderFailure<crate::DateTime<Utc>>> {
    check_rendering(
      [(
        crate::DateTime::from_timestamp(1_643_723_400, 123_456_789),
        "%Y-%m-%d %H:%M:%S%.9f",
        "2022-02-01 13:50:00.123456789",
      )],
      |clock, pattern| clock.format_with_pattern(pattern),
    )
    .map(drop)
  }

  #[cfg(all(feature = "std", feature = "unstable-locales", feature = "alloc"))]
  #[test]
  fn test_with_locale_delayed_write_to() -> Result<(), RenderFailure<crate::DateTime<Utc>>> {
    use crate::format::Locale;
    check_rendering(
      [(
        crate::DateTime::from_timestamp(1_643_723_400, 123_456_789),
        "%A, %B %d, %Y",
        "\u{706b}\u{66dc}\u{65e5}, 2\u{6708} 01, 2022",
      )],
      |clock, pattern| clock.format_localized(pattern, Locale::ja_JP),
    )
    .map(drop)
  }

  #[test]
  #[cfg(feature = "alloc")]
  fn test_date_format() -> Result<(), RenderFailure<NaiveDate>> {
    let march = NaiveDate::from_ymd_opt(2012, 3, 4);
    let dates = [
      (march, "%Y,%C,%y,%G,%g", "2012,20,12,2012,12"),
      (march, "%m,%b,%h,%B", "03,Mar,Mar,March"),
      (march, "%q", "1"),
      (march, "%d,%e", "04, 4"),
      (march, "%U,%W,%V", "10,09,09"),
      (march, "%a,%A,%w,%u", "Sun,Sunday,0,7"),
      (march, "%j", "064"),
      (march, "%D,%x", "03/04/12,03/04/12"),
      (march, "%F", "2012-03-04"),
      (march, "%v", " 4-Mar-2012"),
      (march, "%t%n%%%n%t", "\t\n%\n\t"),
      (NaiveDate::from_ymd_opt(2007, 12, 31), "%G,%g,%U,%W,%V", "2008,08,52,53,01"),
      (NaiveDate::from_ymd_opt(2010, 1, 3), "%G,%g,%U,%W,%V", "2009,09,01,00,53"),
    ];
    let years = [
      (12345, "+12345"),
      (1234, "1234"),
      (123, "0123"),
      (12, "0012"),
      (1, "0001"),
      (0, "0000"),
      (-1, "-0001"),
      (-12, "-0012"),
      (-123, "-0123"),
      (-1234, "-1234"),
      (-12345, "-12345"),
    ]
    .map(|(year, expected)| (NaiveDate::from_ymd_opt(year, 1, 1), "%Y", expected));
    check_rendering(dates.into_iter().chain(years), NaiveDate::format_with_pattern).map(drop)
  }

  #[test]
  #[cfg(feature = "alloc")]
  fn test_time_format() -> Result<(), RenderFailure<NaiveTime>> {
    let nanos = NaiveTime::from_hms_nano_opt(3, 5, 7, 98_765_432);
    let micros = NaiveTime::from_hms_micro_opt(3, 5, 7, 432_100);
    let millis = NaiveTime::from_hms_milli_opt(3, 5, 7, 210);
    let whole = NaiveTime::from_hms_opt(3, 5, 7);
    let samples = [
      (nanos, "%H,%k,%I,%l,%P,%p", "03, 3,03, 3,am,AM"),
      (nanos, "%M", "05"),
      (nanos, "%S,%f,%.f", "07,098765432,.098765432"),
      (nanos, "%.3f,%.6f,%.9f", ".098,.098765,.098765432"),
      (nanos, "%R", "03:05"),
      (nanos, "%T,%X", "03:05:07,03:05:07"),
      (nanos, "%r", "03:05:07 AM"),
      (nanos, "%t%n%%%n%t", "\t\n%\n\t"),
      (micros, "%S,%f,%.f", "07,432100000,.432100"),
      (micros, "%.3f,%.6f,%.9f", ".432,.432100,.432100000"),
      (millis, "%S,%f,%.f", "07,210000000,.210"),
      (millis, "%.3f,%.6f,%.9f", ".210,.210000,.210000000"),
      (whole, "%S,%f,%.f", "07,000000000,"),
      (whole, "%.3f,%.6f,%.9f", ".000,.000000,.000000000"),
      (NaiveTime::from_hms_opt(13, 57, 9), "%r", "01:57:09 PM"),
      (NaiveTime::from_hms_milli_opt(23, 59, 59, 1000), "%X", "23:59:60"),
    ];
    check_rendering(samples, NaiveTime::format_with_pattern).map(drop)
  }

  #[test]
  #[cfg(feature = "alloc")]
  fn test_datetime_format() -> Result<(), RenderFailure<crate::NaiveDateTime>> {
    let morning = NaiveDate::from_ymd_opt(2010, 9, 8).and_then(|day| day.and_hms_milli_opt(7, 6, 54, 321));
    let leap = NaiveDate::from_ymd_opt(2012, 6, 30).and_then(|day| day.and_hms_milli_opt(23, 59, 59, 1000));
    check_rendering(
      [
        (morning, "%c", "Wed Sep  8 07:06:54 2010"),
        (morning, "%s", "1283929614"),
        (morning, "%t%n%%%n%t", "\t\n%\n\t"),
        (leap, "%c", "Sat Jun 30 23:59:60 2012"),
        (leap, "%s", "1341100799"),
      ],
      crate::NaiveDateTime::format_with_pattern,
    )
    .map(drop)
  }

  #[test]
  #[cfg(feature = "alloc")]
  fn test_datetime_format_alignment() -> crate::PredicateTest<Option<[String; 13]>> {
    let output = zoned_reading(&Utc, (2007, 1, 2), (12, 34, 56, 123_456_789))
      .single()
      .map(|reading| {
        let percent = reading.format_with_pattern("%%");
        let year = reading.format_with_pattern("%Y");
        let zone = reading.format_with_pattern("%Z");
        let calendar = reading.format_with_pattern("%Y %B %d");
        let clock = reading.format_with_pattern("%T%.6f");
        [
          format!("{percent:>4}"),
          format!("{percent:<4}"),
          format!("{percent:^4}"),
          format!("{year:—>6}"),
          format!("{year:—<6}"),
          format!("{year:—^6}"),
          format!("{zone:>5}"),
          format!("{zone:<5}"),
          format!("{zone:^5}"),
          format!("{calendar:>17}"),
          format!("{calendar:<17}"),
          format!("{calendar:^17}"),
          format!("{clock:.13}"),
        ]
      });
    let expected = [
      "   %", "%   ", " %  ", "\u{2014}\u{2014}2007", "2007\u{2014}\u{2014}", "\u{2014}2007\u{2014}", "  UTC", "UTC  ", " UTC ",
      "  2007 January 02", "2007 January 02  ", " 2007 January 02 ", "12:34:56.1234",
    ];
    strict_test_support::ensure_that(
      output,
      "alignment, Unicode fill and precision apply to the complete formatted reading",
      |rendered| {
        rendered
          .as_ref()
          .is_some_and(|rows| rows.iter().zip(expected).all(|(actual, text)| actual == text))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// A formatted offset with its complete policy, output, and native writer outcome.
  #[derive(Debug)]
  struct OffsetTextCase {
    /// Precision, delimiters, zero-offset spelling and padding.
    format:   OffsetFormat,
    /// Signed seconds supplied to the fixed-offset constructor.
    seconds:  i32,
    /// Reference spelling for this offset and formatting policy.
    expected: &'static str,
    /// Fixed offset, output retained by the writer and actual formatting outcome.
    actual:   Option<(FixedOffset, String, fmt::Result)>,
  }

  impl OffsetTextCase {
    /// Render the supplied displacement and retain the result alongside its reference spelling.
    fn new(format: OffsetFormat, seconds: i32, expected: &'static str) -> Self {
      let actual = FixedOffset::east_opt(seconds).map(|offset| {
        let mut output = String::new();
        let written = format.write_offset(&mut output, offset);
        (offset, output, written)
      });
      Self {
        format,
        seconds,
        expected,
        actual,
      }
    }

    /// The original signed offset must render successfully under the selected Zulu policy.
    fn matches(&self) -> bool {
      matches!(self.actual, Some((offset, ref text, Ok(()))) if offset.local_minus_utc() == self.seconds
        && text == self.expected && (self.format.allow_zulu || text != "Z"))
    }
  }

  /// Six padding and Zulu policies for the same seven displacements.
  type OffsetStyles = [[&'static str; 7]; 6];
  /// Hours-only output has no component separator in either colon policy.
  const HOURS_ONLY: OffsetStyles = [
    ["+03", "-03", "+11", "-11", "+02", "-12", "+00"],
    ["+03", "-03", "+11", "-11", "+02", "-12", "Z"],
    [" +3", " -3", "+11", "-11", " +2", "-12", " +0"],
    [" +3", " -3", "+11", "-11", " +2", "-12", "Z"],
    ["+3", "-3", "+11", "-11", "+2", "-12", "+0"],
    ["+3", "-3", "+11", "-11", "+2", "-12", "Z"],
  ];

  /// Expected spellings with and without colons in each precision.
  const OFFSET_SPELLINGS: [(OffsetPrecision, [OffsetStyles; 2]); 6] = [
    (OffsetPrecision::Hours, [HOURS_ONLY; 2]),
    (OffsetPrecision::Minutes, [
      [
        ["+03:45", "-03:30", "+11:00", "-11:00", "+02:34", "-12:35", "+00:00"],
        ["+03:45", "-03:30", "+11:00", "-11:00", "+02:34", "-12:35", "Z"],
        [" +3:45", " -3:30", "+11:00", "-11:00", " +2:34", "-12:35", " +0:00"],
        [" +3:45", " -3:30", "+11:00", "-11:00", " +2:34", "-12:35", "Z"],
        ["+3:45", "-3:30", "+11:00", "-11:00", "+2:34", "-12:35", "+0:00"],
        ["+3:45", "-3:30", "+11:00", "-11:00", "+2:34", "-12:35", "Z"],
      ],
      [
        ["+0345", "-0330", "+1100", "-1100", "+0234", "-1235", "+0000"],
        ["+0345", "-0330", "+1100", "-1100", "+0234", "-1235", "Z"],
        [" +345", " -330", "+1100", "-1100", " +234", "-1235", " +000"],
        [" +345", " -330", "+1100", "-1100", " +234", "-1235", "Z"],
        ["+345", "-330", "+1100", "-1100", "+234", "-1235", "+000"],
        ["+345", "-330", "+1100", "-1100", "+234", "-1235", "Z"],
      ],
    ]),
    (OffsetPrecision::Seconds, [
      [
        [
          "+03:45:00", "-03:30:00", "+11:00:00", "-11:00:22", "+02:34:26", "-12:34:30", "+00:00:00",
        ],
        [
          "+03:45:00", "-03:30:00", "+11:00:00", "-11:00:22", "+02:34:26", "-12:34:30", "Z",
        ],
        [
          " +3:45:00", " -3:30:00", "+11:00:00", "-11:00:22", " +2:34:26", "-12:34:30", " +0:00:00",
        ],
        [
          " +3:45:00", " -3:30:00", "+11:00:00", "-11:00:22", " +2:34:26", "-12:34:30", "Z",
        ],
        [
          "+3:45:00", "-3:30:00", "+11:00:00", "-11:00:22", "+2:34:26", "-12:34:30", "+0:00:00",
        ],
        ["+3:45:00", "-3:30:00", "+11:00:00", "-11:00:22", "+2:34:26", "-12:34:30", "Z"],
      ],
      [
        ["+034500", "-033000", "+110000", "-110022", "+023426", "-123430", "+000000"],
        ["+034500", "-033000", "+110000", "-110022", "+023426", "-123430", "Z"],
        [" +34500", " -33000", "+110000", "-110022", " +23426", "-123430", " +00000"],
        [" +34500", " -33000", "+110000", "-110022", " +23426", "-123430", "Z"],
        ["+34500", "-33000", "+110000", "-110022", "+23426", "-123430", "+00000"],
        ["+34500", "-33000", "+110000", "-110022", "+23426", "-123430", "Z"],
      ],
    ]),
    (OffsetPrecision::OptionalMinutes, [
      [
        ["+03:45", "-03:30", "+11", "-11", "+02:34", "-12:35", "+00"],
        ["+03:45", "-03:30", "+11", "-11", "+02:34", "-12:35", "Z"],
        [" +3:45", " -3:30", "+11", "-11", " +2:34", "-12:35", " +0"],
        [" +3:45", " -3:30", "+11", "-11", " +2:34", "-12:35", "Z"],
        ["+3:45", "-3:30", "+11", "-11", "+2:34", "-12:35", "+0"],
        ["+3:45", "-3:30", "+11", "-11", "+2:34", "-12:35", "Z"],
      ],
      [
        ["+0345", "-0330", "+11", "-11", "+0234", "-1235", "+00"],
        ["+0345", "-0330", "+11", "-11", "+0234", "-1235", "Z"],
        [" +345", " -330", "+11", "-11", " +234", "-1235", " +0"],
        [" +345", " -330", "+11", "-11", " +234", "-1235", "Z"],
        ["+345", "-330", "+11", "-11", "+234", "-1235", "+0"],
        ["+345", "-330", "+11", "-11", "+234", "-1235", "Z"],
      ],
    ]),
    (OffsetPrecision::OptionalSeconds, [
      [
        ["+03:45", "-03:30", "+11:00", "-11:00:22", "+02:34:26", "-12:34:30", "+00:00"],
        ["+03:45", "-03:30", "+11:00", "-11:00:22", "+02:34:26", "-12:34:30", "Z"],
        [" +3:45", " -3:30", "+11:00", "-11:00:22", " +2:34:26", "-12:34:30", " +0:00"],
        [" +3:45", " -3:30", "+11:00", "-11:00:22", " +2:34:26", "-12:34:30", "Z"],
        ["+3:45", "-3:30", "+11:00", "-11:00:22", "+2:34:26", "-12:34:30", "+0:00"],
        ["+3:45", "-3:30", "+11:00", "-11:00:22", "+2:34:26", "-12:34:30", "Z"],
      ],
      [
        ["+0345", "-0330", "+1100", "-110022", "+023426", "-123430", "+0000"],
        ["+0345", "-0330", "+1100", "-110022", "+023426", "-123430", "Z"],
        [" +345", " -330", "+1100", "-110022", " +23426", "-123430", " +000"],
        [" +345", " -330", "+1100", "-110022", " +23426", "-123430", "Z"],
        ["+345", "-330", "+1100", "-110022", "+23426", "-123430", "+000"],
        ["+345", "-330", "+1100", "-110022", "+23426", "-123430", "Z"],
      ],
    ]),
    (OffsetPrecision::OptionalMinutesAndSeconds, [
      [
        ["+03:45", "-03:30", "+11", "-11:00:22", "+02:34:26", "-12:34:30", "+00"],
        ["+03:45", "-03:30", "+11", "-11:00:22", "+02:34:26", "-12:34:30", "Z"],
        [" +3:45", " -3:30", "+11", "-11:00:22", " +2:34:26", "-12:34:30", " +0"],
        [" +3:45", " -3:30", "+11", "-11:00:22", " +2:34:26", "-12:34:30", "Z"],
        ["+3:45", "-3:30", "+11", "-11:00:22", "+2:34:26", "-12:34:30", "+0"],
        ["+3:45", "-3:30", "+11", "-11:00:22", "+2:34:26", "-12:34:30", "Z"],
      ],
      [
        ["+0345", "-0330", "+11", "-110022", "+023426", "-123430", "+00"],
        ["+0345", "-0330", "+11", "-110022", "+023426", "-123430", "Z"],
        [" +345", " -330", "+11", "-110022", " +23426", "-123430", " +0"],
        [" +345", " -330", "+11", "-110022", " +23426", "-123430", "Z"],
        ["+345", "-330", "+11", "-110022", "+23426", "-123430", "+0"],
        ["+345", "-330", "+11", "-110022", "+23426", "-123430", "Z"],
      ],
    ]),
  ];

  #[test]
  fn test_offset_formatting() -> Result<(), strict_test_support::PredicateFailure<OffsetTextCase>> {
    let displacements = [13_500, -12_600, 39_600, -39_622, 9266, -45_270, 0];
    let styles = [
      (Pad::Zero, false),
      (Pad::Zero, true),
      (Pad::Space, false),
      (Pad::Space, true),
      (Pad::None, false),
      (Pad::None, true),
    ];
    let offset_format = |precision, colons, (padding, allow_zulu)| OffsetFormat {
      precision,
      colons,
      allow_zulu,
      padding,
    };
    for &(precision, [ref colon_rows, ref plain_rows]) in &OFFSET_SPELLINGS {
      let formats = [
        (Colons::Colon, colon_rows),
        (Colons::None, plain_rows),
        (Colons::Maybe, plain_rows),
      ]
      .into_iter()
      .flat_map(|(colons, rows)| {
        styles
          .into_iter()
          .zip(rows)
          .map(move |(style, row)| (offset_format(precision, colons, style), row))
      });
      let observations = formats.flat_map(|(format, row)| {
        displacements
          .into_iter()
          .zip(row)
          .map(move |(seconds, &expected)| OffsetTextCase::new(format, seconds, expected))
      });
      for observed in observations {
        strict_test_support::ensure_that(
          observed,
          "offset precision, delimiter, padding and Z spellings",
          OffsetTextCase::matches,
        )
        .map(drop)?;
      }
    }
    Ok(())
  }

  #[cfg(feature = "alloc")]
  #[test]
  fn test_offset_minute_rounding_no_24h_rollover() -> crate::PredicateTest<([OffsetTextCase; 6], OffsetWire)> {
    let cases = [
      (86_399, Colons::Colon, "+23:59"),
      (86_399, Colons::None, "+2359"),
      (86_370, Colons::Colon, "+23:59"),
      (-86_399, Colons::Colon, "-23:59"),
      (-86_370, Colons::None, "-2359"),
      (86_369, Colons::Colon, "+23:59"),
    ];
    let rows = cases.map(|(seconds, colons, expected)| {
      OffsetTextCase::new(
        OffsetFormat {
          precision: OffsetPrecision::Minutes,
          colons,
          allow_zulu: false,
          padding: Pad::Zero,
        },
        seconds,
        expected,
      )
    });
    let wire = FixedOffset::east_opt(86_399)
      .and_then(|zone| zone.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).single())
      .map(|reading| {
        let text = reading.to_rfc3339();
        let decoded = crate::DateTime::parse_from_rfc3339(&text);
        (text, decoded)
      });
    strict_test_support::ensure_that(
      (rows, wire),
      "minute rounding stays inside RFC 3339's offset range on both sides of midnight",
      |observed| {
        observed.0.iter().all(OffsetTextCase::matches)
          && observed.1.as_ref().is_some_and(|sample| {
            sample.0 == "2020-01-01T00:00:00+23:59"
              && sample
                .1
                .as_ref()
                .is_ok_and(|instant| instant.offset().local_minus_utc() == 86_340)
          })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Public RFC output and the parser's complete reading at the offset limit.
  type OffsetWire = Option<(String, crate::ParseResult<crate::DateTime<FixedOffset>>)>;
}
