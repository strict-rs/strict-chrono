// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! `strftime`/`strptime`-inspired date and time formatting syntax.
//!
//! ## Specifiers
//!
//! The following specifiers are available both to formatting and parsing.
//!
//! | Spec. | Example  | Description                                                                |
//! |-------|----------|----------------------------------------------------------------------------|
//! |       |          | **DATE SPECIFIERS:**                                                       |
//! | `%Y`  | `2001`   | The full proleptic Gregorian year, zero-padded to 4 digits. chrono supports years from -262144 to 262143. Note: years before 1 BCE or after 9999 CE, require an initial sign (+/-).|
//! | `%C`  | `20`     | The proleptic Gregorian year divided by 100, zero-padded to 2 digits. [^1] |
//! | `%y`  | `01`     | The proleptic Gregorian year modulo 100, zero-padded to 2 digits. [^1]     |
//! |       |          |                                                                            |
//! | `%q`  | `1`      | Quarter of year (1-4)                                                      |
//! | `%m`  | `07`     | Month number (01--12), zero-padded to 2 digits.                            |
//! | `%b`  | `Jul`    | Abbreviated month name. Always 3 letters.                                  |
//! | `%B`  | `July`   | Full month name. Also accepts corresponding abbreviation in parsing.       |
//! | `%h`  | `Jul`    | Same as `%b`.                                                              |
//! |       |          |                                                                            |
//! | `%d`  | `08`     | Day number (01--31), zero-padded to 2 digits.                              |
//! | `%e`  | ` 8`     | Same as `%d` but space-padded. Same as `%_d`.                              |
//! |       |          |                                                                            |
//! | `%a`  | `Sun`    | Abbreviated weekday name. Always 3 letters.                                |
//! | `%A`  | `Sunday` | Full weekday name. Also accepts corresponding abbreviation in parsing.     |
//! | `%w`  | `0`      | Sunday = 0, Monday = 1, ..., Saturday = 6.                                 |
//! | `%u`  | `7`      | Monday = 1, Tuesday = 2, ..., Sunday = 7. (ISO 8601)                       |
//! |       |          |                                                                            |
//! | `%U`  | `28`     | Week number starting with Sunday (00--53), zero-padded to 2 digits. [^2]   |
//! | `%W`  | `27`     | Same as `%U`, but week 1 starts with the first Monday in that year instead.|
//! |       |          |                                                                            |
//! | `%G`  | `2001`   | Same as `%Y` but uses the year number in ISO 8601 week date. [^3]          |
//! | `%g`  | `01`     | Same as `%y` but uses the year number in ISO 8601 week date. [^3]          |
//! | `%V`  | `27`     | Same as `%U` but uses the week number in ISO 8601 week date (01--53). [^3] |
//! |       |          |                                                                            |
//! | `%j`  | `189`    | Day of the year (001--366), zero-padded to 3 digits.                       |
//! |       |          |                                                                            |
//! | `%D`  | `07/08/01`    | Month-day-year format. Same as `%m/%d/%y`.                            |
//! | `%x`  | `07/08/01`    | Locale's date representation (e.g., 12/31/99).                        |
//! | `%F`  | `2001-07-08`  | Year-month-day format (ISO 8601). Same as `%Y-%m-%d`.                 |
//! | `%v`  | ` 8-Jul-2001` | Day-month-year format. Same as `%e-%b-%Y`.                            |
//! |       |          |                                                                            |
//! |       |          | **TIME SPECIFIERS:**                                                       |
//! | `%H`  | `00`     | Hour number (00--23), zero-padded to 2 digits.                             |
//! | `%k`  | ` 0`     | Same as `%H` but space-padded. Same as `%_H`.                              |
//! | `%I`  | `12`     | Hour number in 12-hour clocks (01--12), zero-padded to 2 digits.           |
//! | `%l`  | `12`     | Same as `%I` but space-padded. Same as `%_I`.                              |
//! |       |          |                                                                            |
//! | `%P`  | `am`     | `am` or `pm` in 12-hour clocks.                                            |
//! | `%p`  | `AM`     | `AM` or `PM` in 12-hour clocks.                                            |
//! |       |          |                                                                            |
//! | `%M`  | `34`     | Minute number (00--59), zero-padded to 2 digits.                           |
//! | `%S`  | `60`     | Second number (00--60), zero-padded to 2 digits. [^4]                      |
//! | `%f`  | `26490000`    | Number of nanoseconds since last whole second. [^7]                   |
//! | `%.f` | `.026490`| Decimal fraction of a second. Consumes the leading dot. [^7]               |
//! | `%.3f`| `.026`        | Decimal fraction of a second with a fixed length of 3.                |
//! | `%.6f`| `.026490`     | Decimal fraction of a second with a fixed length of 6.                |
//! | `%.9f`| `.026490000`  | Decimal fraction of a second with a fixed length of 9.                |
//! | `%3f` | `026`         | Decimal fraction of a second like `%.3f` but without the leading dot. |
//! | `%6f` | `026490`      | Decimal fraction of a second like `%.6f` but without the leading dot. |
//! | `%9f` | `026490000`   | Decimal fraction of a second like `%.9f` but without the leading dot. |
//! |       |               |                                                                       |
//! | `%R`  | `00:34`       | Hour-minute format. Same as `%H:%M`.                                  |
//! | `%T`  | `00:34:60`    | Hour-minute-second format. Same as `%H:%M:%S`.                        |
//! | `%X`  | `00:34:60`    | Locale's time representation (e.g., 23:13:48).                        |
//! | `%r`  | `12:34:60 AM` | Locale's 12 hour clock time. (e.g., 11:11:04 PM). Falls back to `%X` if the locale does not have a 12 hour clock format. |
//! |       |          |                                                                            |
//! |       |          | **TIME ZONE SPECIFIERS:**                                                  |
//! | `%Z`  | `ACST`   | Local time zone name. Skips all non-whitespace characters during parsing. Identical to `%:z` when formatting. [^8] |
//! | `%z`  | `+0930`  | Offset from the local time to UTC (with UTC being `+0000`).                |
//! | `%:z` | `+09:30` | Same as `%z` but with a colon.                                             |
//! |`%::z`|`+09:30:00`| Offset from the local time to UTC with seconds.                            |
//! |`%:::z`| `+09`    | Offset from the local time to UTC without minutes.                         |
//! | `%#z` | `+09`    | *Parsing only:* Same as `%z` but allows minutes to be missing or present.  |
//! |       |          |                                                                            |
//! |       |          | **DATE & TIME SPECIFIERS:**                                                |
//! |`%c`|`Sun Jul  8 00:34:60 2001`|Locale's date and time (e.g., Thu Mar  3 23:05:25 2005).       |
//! | `%+`  | `2001-07-08T00:34:60.026490+09:30` | ISO 8601 / RFC 3339 date & time format. [^5]     |
//! |       |               |                                                                       |
//! | `%s`  | `994518299`   | UNIX timestamp, the number of seconds since 1970-01-01 00:00 UTC. [^6]|
//! |       |          |                                                                            |
//! |       |          | **SPECIAL SPECIFIERS:**                                                    |
//! | `%t`  |          | Literal tab (`\t`).                                                        |
//! | `%n`  |          | Literal newline (`\n`).                                                    |
//! | `%%`  |          | Literal percent sign.                                                      |
//!
//! It is possible to override the default padding behavior of numeric specifiers `%?`.
//! This is not allowed for other specifiers and will result in the `BAD_FORMAT` error.
//!
//! Modifier | Description
//! -------- | -----------
//! `%-?`    | Suppresses any padding including spaces and zeroes. (e.g. `%j` = `012`, `%-j` = `12`)
//! `%_?`    | Uses spaces as a padding. (e.g. `%j` = `012`, `%_j` = ` 12`)
//! `%0?`    | Uses zeroes as a padding. (e.g. `%e` = ` 9`, `%0e` = `09`)
//!
//! Notes:
//!
//! [^1]: `%C`, `%y`:
//! Century uses floor division and the year within the century uses its nonnegative remainder. Year
//! -1 prints `-1` and `99` respectively. For `%y`, values greater or equal to 70 are interpreted as
//! being in the 20th century, values smaller than 70 in the 21st century.
//!
//! [^2]: `%U`:
//! Week 1 starts with the first Sunday in that year.
//! It is possible to have week 0 for days before the first Sunday.
//!
//! [^3]: `%G`, `%g`, `%V`:
//! Week 1 is the first week with at least 4 days in that year.
//! Week 0 does not exist, so this should be used with `%G` or `%g`.
//!
//! [^4]: `%S`:
//! It accounts for leap seconds, so `60` is possible.
//!
//! [^5]: `%+`: Same as `%Y-%m-%dT%H:%M:%S%.f%:z`, i.e. 0, 3, 6 or 9 fractional
//! digits for seconds and colons in the time zone offset.
//! <br>
//! <br>
//! This format also supports having a `Z` or `UTC` in place of `%:z`. They
//! are equivalent to `+00:00`.
//! <br>
//! <br>
//! Note that all `T`, `Z`, and `UTC` are parsed case-insensitively.
//! <br>
//! <br>
//! The typical `strftime` implementations have different (and locale-dependent)
//! formats for this specifier. While Chrono's format for `%+` is far more
//! stable, it is best to avoid this specifier if you want to control the exact
//! output.
//!
//! [^6]: `%s`:
//! This is not padded and can be negative.
//! For the purpose of Chrono, it only accounts for non-leap seconds
//! so it slightly differs from ISO C `strftime` behavior.
//!
//! [^7]: `%f`, `%.f`:
//! <br>
//! `%f` and `%.f` are notably different formatting specifiers.<br>
//! `%f` counts the number of nanoseconds since the last whole second, while `%.f` is a fraction of
//! a second.<br>
//! Example: 7μs is formatted as `7000` with `%f`, and formatted as `.000007` with `%.f`.
//!
//! [^8]: `%Z`:
//! Since `chrono` is not aware of timezones beyond their offsets, this specifier
//! only prints the offset** when used for formatting. The timezone abbreviation
//! will NOT be printed. See [this issue](https://github.com/chronotope/chrono/issues/960)
//! for more information.
//! <br>
//! <br>
//! Offset will not be populated from the parsed data, nor will it be validated.
//! Timezone is completely ignored. Similar to the glibc `strptime` treatment of
//! this format code.
//! <br>
//! <br>
//! It is not possible to reliably convert from an abbreviation to an offset,
//! for example CDT can mean either Central Daylight Time (North America) or
//! China Daylight Time.

#[cfg(all(feature = "alloc", not(feature = "std"), not(test)))]
use alloc::vec::Vec;
use core::str::Chars;

#[cfg(any(feature = "alloc", feature = "std"))]
use super::BAD_FORMAT;
use super::Fixed;
use super::InternalInternal;
use super::Item;
#[cfg(feature = "unstable-locales")]
use super::Locale;
use super::Numeric;
use super::Pad;
#[cfg(any(feature = "alloc", feature = "std"))]
use super::ParseError;
use super::fixed;
use super::internal_fixed;
#[cfg(feature = "unstable-locales")]
use super::locales;
use super::num;
use super::num0;
use super::nums;

/// Parsing iterator for `strftime`-like format strings.
///
/// See the [`format::strftime` module](crate::format::strftime) for supported formatting
/// specifiers.
///
/// `StrftimeItems` is used in combination with more low-level methods such as [`format::parse()`]
/// or [`format_with_items`].
///
/// If formatting or parsing date and time values is not performance-critical, the methods
/// [`parse_from_str`] and [`format`] on types such as [`DateTime`](crate::DateTime) are easier to
/// use.
///
/// [`format`]: crate::DateTime::format_with_pattern
/// [`format_with_items`]: crate::DateTime::format_with_items
/// [`parse_from_str`]: crate::DateTime::parse_from_str
/// [`DateTime`]: crate::DateTime
/// [`format::parse()`]: crate::format::parse()
#[derive(Clone, Debug)]
pub struct StrftimeItems<'a> {
  /// Remaining portion of the string.
  remainder:  &'a str,
  /// If the current specifier is composed of multiple formatting items (e.g. `%+`),
  /// `queue` stores a slice of `Item`s that have to be returned one by one.
  queue:      &'static [Item<'static>],
  /// Emit the source spelling of malformed specifiers.
  lenient:    bool,
  /// Unconsumed portion of the locale's selected date or time pattern.
  #[cfg(feature = "unstable-locales")]
  locale_str: &'a str,
  /// Requested locale for date and time shorthands.
  #[cfg(feature = "unstable-locales")]
  locale:     Option<Locale>,
}

#[cfg(feature = "defmt")]
impl defmt::Format for StrftimeItems<'_> {
  fn format(&self, formatter: defmt::Formatter<'_>) {
    #[cfg(not(feature = "unstable-locales"))]
    defmt::write!(
      formatter,
      "StrftimeItems {{ remainder: {=str:?}, queue: {:?}, lenient: {=bool:?} }}",
      self.remainder,
      self.queue,
      self.lenient,
    );
    // Format the locale name through Debug to avoid the upstream recursive defmt implementation.
    #[cfg(feature = "unstable-locales")]
    defmt::write!(
      formatter,
      "StrftimeItems {{ remainder: {=str:?}, queue: {:?}, lenient: {=bool:?}, locale_str: {=str:?}, locale: {:?} }}",
      self.remainder,
      self.queue,
      self.lenient,
      self.locale_str,
      self.locale.as_ref().map(defmt::Debug2Format),
    );
  }
}

/// A composite directive expands either to fixed items or to a platform-independent locale pattern.
enum Expansion {
  /// The default grammar, shared by the POSIX directives and their unlocalized equivalents.
  Items(&'static [Item<'static>]),
  /// A date or time pattern supplied by the locale table.
  #[cfg(feature = "unstable-locales")]
  Pattern(&'static str),
}

impl<'a> StrftimeItems<'a> {
  /// Creates a new parsing iterator from a `strftime`-like format string.
  ///
  /// # Errors
  ///
  /// While iterating [`Item::Error`] will be returned if the format string contains an invalid
  /// or unrecognized formatting specifier.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::format::Item;
  /// use chrono::format::Numeric;
  /// use chrono::format::Pad;
  /// use chrono::format::StrftimeItems;
  ///
  /// let strftime_parser = StrftimeItems::new("%F"); // %F: year-month-day (ISO 8601)
  ///
  /// const ISO8601_YMD_ITEMS: &[Item<'static>] = &[
  ///   Item::Numeric(Numeric::Year, Pad::Zero),
  ///   Item::Literal("-"),
  ///   Item::Numeric(Numeric::Month, Pad::Zero),
  ///   Item::Literal("-"),
  ///   Item::Numeric(Numeric::Day, Pad::Zero),
  /// ];
  /// strict_test_support::ensure_eq(
  ///   strftime_parser.collect::<Vec<_>>(),
  ///   ISO8601_YMD_ITEMS.to_vec(),
  ///   "the ISO date shorthand expands to year, month, and day directives",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn new(format: &'a str) -> Self {
    StrftimeItems {
      remainder: format,
      queue: &[],
      lenient: false,
      #[cfg(feature = "unstable-locales")]
      locale_str: "",
      #[cfg(feature = "unstable-locales")]
      locale: None,
    }
  }

  /// The same as [`StrftimeItems::new`], but returns [`Item::Literal`] instead of [`Item::Error`].
  ///
  /// Useful for formatting according to potentially invalid format strings.
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::format::Item;
  /// use chrono::format::Numeric;
  /// use chrono::format::Pad;
  /// use chrono::format::StrftimeItems;
  ///
  /// let strftime_parser = StrftimeItems::new_lenient("%Y-%Q"); // %Y: year, %Q: invalid
  ///
  /// const ITEMS: &[Item<'static>] =
  ///   &[Item::Numeric(Numeric::Year, Pad::Zero), Item::Literal("-"), Item::Literal("%Q")];
  /// strict_test_support::ensure_eq(
  ///   strftime_parser.collect::<Vec<_>>(),
  ///   ITEMS.to_vec(),
  ///   "lenient parsing preserves the invalid directive as a literal",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[must_use]
  pub const fn new_lenient(format: &'a str) -> Self {
    StrftimeItems {
      remainder: format,
      queue: &[],
      lenient: true,
      #[cfg(feature = "unstable-locales")]
      locale_str: "",
      #[cfg(feature = "unstable-locales")]
      locale: None,
    }
  }

  /// Creates a new parsing iterator from a `strftime`-like format string, with some formatting
  /// specifiers adjusted to match [`Locale`].
  ///
  /// Note: `StrftimeItems::new_with_locale` only localizes the *format*. You usually want to
  /// combine it with other locale-aware methods such as
  /// [`DateTime::format_localized_with_items`] to get things like localized month or day names.
  ///
  /// The `%x` formatting specifier will use the local date format, `%X` the local time format,
  ///  and `%c` the local format for date and time.
  /// `%r` will use the local 12-hour clock format (e.g., 11:11:04 PM). Not all locales have such
  /// a format, in which case we fall back to a 24-hour clock (`%X`).
  ///
  /// See the [`format::strftime` module](crate::format::strftime) for all supported formatting
  /// specifiers.
  ///
  ///  [`DateTime::format_localized_with_items`]: crate::DateTime::format_localized_with_items
  ///
  /// # Errors
  ///
  /// While iterating [`Item::Error`] will be returned if the format string contains an invalid
  /// or unrecognized formatting specifier.
  ///
  /// # Example
  ///
  /// ```
  /// # #[cfg(feature = "alloc")]
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::FixedOffset;
  /// use chrono::TimeZone;
  /// use chrono::format::Locale;
  /// use chrono::format::StrftimeItems;
  /// let instant = FixedOffset::east_opt(32_400)
  ///   .and_then(|zone| zone.with_ymd_and_hms(2023, 7, 11, 0, 34, 59).single());
  ///
  /// // Locale-specific items select each locale's date format.
  /// let dates = [Locale::en_US, Locale::ko_KR, Locale::ja_JP].map(|locale| {
  ///   instant.map(|reading| {
  ///     let mut text = String::new();
  ///     let written = reading
  ///       .format_with_items(StrftimeItems::new_with_locale("%x", locale))
  ///       .write_to(&mut text);
  ///     (text, written)
  ///   })
  /// });
  /// let expected = ["07/11/2023", "2023년 07월 11일", "2023年07月11日"];
  /// strict_test_support::ensure_eq(
  ///   dates,
  ///   expected.map(|text| Some((text.to_owned(), Ok(())))),
  ///   "localized date order and literals",
  /// )
  /// .map(drop)
  /// # }
  /// # #[cfg(not(feature = "alloc"))]
  /// # fn main() {}
  /// ```
  #[cfg(feature = "unstable-locales")]
  #[must_use]
  pub const fn new_with_locale(format: &'a str, locale: Locale) -> Self {
    StrftimeItems {
      remainder:  format,
      queue:      &[],
      lenient:    false,
      locale_str: "",
      locale:     Some(locale),
    }
  }

  /// Parse format string into a `Vec` of formatting [`Item`]'s.
  ///
  /// If you need to format or parse multiple values with the same format string, it is more
  /// efficient to convert it to a `Vec` of formatting [`Item`]'s than to re-parse the format
  /// string on every use.
  ///
  /// The `format_with_items` methods on [`DateTime`], [`NaiveDateTime`], [`NaiveDate`] and
  /// [`NaiveTime`] accept the result for formatting. [`format::parse()`] can make use of it for
  /// parsing.
  ///
  /// [`DateTime`]: crate::DateTime::format_with_items
  /// [`NaiveDateTime`]: crate::NaiveDateTime::format_with_items
  /// [`NaiveDate`]: crate::NaiveDate::format_with_items
  /// [`NaiveTime`]: crate::NaiveTime::format_with_items
  /// [`format::parse()`]: crate::format::parse()
  ///
  /// # Errors
  ///
  /// Returns an error if the format string contains an invalid or unrecognized formatting
  /// specifier and the [`StrftimeItems`] wasn't constructed with
  /// [`new_lenient`][Self::new_lenient].
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::ParseError;
  /// use chrono::format::Parsed;
  /// use chrono::format::StrftimeItems;
  /// use chrono::format::parse;
  ///
  /// let expected_text = "11 Jul 2023  9.00";
  /// let readings = (|| {
  ///   let items = StrftimeItems::new("%e %b %Y %k.%M").parse()?;
  ///   let expected_time =
  ///     NaiveDate::from_ymd_opt(2023, 7, 11).and_then(|date| date.and_hms_opt(9, 0, 0));
  ///
  ///   let mut text = String::new();
  ///   let written =
  ///     expected_time.map(|instant| instant.format_with_items(items.iter()).write_to(&mut text));
  ///
  ///   let mut parsed = Parsed::new();
  ///   parse(&mut parsed, expected_text, items.iter())?;
  ///   let decoded = parsed.resolve_naive_datetime_with_offset(0);
  ///   Ok::<_, ParseError>((expected_time, written, text, decoded))
  /// })();
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "the parsed directives work for both writing and reading",
  ///   |result| {
  ///     result.as_ref().is_ok_and(|(expected_time, written, text, decoded)| {
  ///       written == &Some(Ok(()))
  ///         && text == expected_text
  ///         && decoded.as_ref().is_ok_and(|instant| expected_time.as_ref() == Some(instant))
  ///     })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[cfg(any(feature = "alloc", feature = "std"))]
  pub fn parse(self) -> Result<Vec<Item<'a>>, ParseError> {
    self.valid_directives().collect()
  }

  /// Retain each parsed directive and report an invalid one to either collecting API.
  #[cfg(any(feature = "alloc", feature = "std"))]
  fn valid_directives(self) -> impl Iterator<Item = Result<Item<'a>, ParseError>> {
    self.map(|directive| (directive != Item::Error).then_some(directive).ok_or(BAD_FORMAT))
  }

  /// Parse format string into a `Vec` of [`Item`]'s that contain no references to slices of the
  /// format string.
  ///
  /// A `Vec` created with [`StrftimeItems::parse`] contains references to the format string,
  /// binding the lifetime of the `Vec` to that string. [`StrftimeItems::parse_to_owned`] will
  /// convert the references to owned types.
  ///
  /// # Errors
  ///
  /// Returns an error if the format string contains an invalid or unrecognized formatting
  /// specifier and the [`StrftimeItems`] wasn't constructed with
  /// [`new_lenient`][Self::new_lenient].
  ///
  /// # Example
  ///
  /// ```
  /// # fn main() -> impl std::process::Termination {
  /// use chrono::NaiveDate;
  /// use chrono::format::Item;
  /// use chrono::format::ParseError;
  /// use chrono::format::StrftimeItems;
  ///
  /// fn format_items(date_fmt: &str, time_fmt: &str) -> Result<Vec<Item<'static>>, ParseError> {
  ///   // `fmt_string` is dropped at the end of this function.
  ///   let fmt_string = format!("{} {}", date_fmt, time_fmt);
  ///   StrftimeItems::new(&fmt_string).parse_to_owned()
  /// }
  ///
  /// let readings = format_items("%e %b %Y", "%k.%M").map(|items| {
  ///   let datetime = NaiveDate::from_ymd_opt(2023, 7, 11).and_then(|date| date.and_hms_opt(9, 0, 0));
  ///   let mut text = String::new();
  ///   let written =
  ///     datetime.map(|instant| instant.format_with_items(items.iter()).write_to(&mut text));
  ///   (written, text)
  /// });
  /// strict_test_support::ensure_eq(
  ///   readings,
  ///   Ok((Some(Ok(())), String::from("11 Jul 2023  9.00"))),
  ///   "the owned directives still format after the source string has been dropped",
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[cfg(any(feature = "alloc", feature = "std"))]
  pub fn parse_to_owned(self) -> Result<Vec<Item<'static>>, ParseError> {
    self
      .valid_directives()
      .map(|directive| directive.map(Item::into_owned))
      .collect()
  }

  /// Consume exactly one directive, literal run, or whitespace run.
  fn parse_next_item(&mut self, original: &'a str) -> Option<(&'a str, Item<'a>)> {
    let mut characters = original.chars();
    let first = characters.next()?;
    if first != '%' {
      let whitespace = first.is_whitespace();
      let boundary = original.find(|character: char| character == '%' || character.is_whitespace() != whitespace);
      let (token, tail) = original.split_at_checked(boundary.unwrap_or(original.len()))?;
      return Some((
        tail,
        if whitespace {
          Item::Space(token)
        } else {
          Item::Literal(token)
        },
      ));
    }
    let Some(prefix) = characters.next() else {
      return Some(("", self.error(original, "")));
    };
    let padding = match prefix {
      '-' => Some(Pad::None),
      '0' => Some(Pad::Zero),
      '_' => Some(Pad::Space),
      _ => None,
    };
    let alternate = prefix == '#';
    let specifier = if padding.is_some() || alternate {
      let Some(next) = characters.next() else {
        return Some(("", self.error(original, "")));
      };
      next
    } else {
      prefix
    };
    let directive = self.modified_directive(specifier, padding, alternate, &mut characters);
    let remainder = characters.as_str();
    Some((remainder, directive.unwrap_or_else(|| self.error(original, remainder))))
  }

  /// Apply numeric padding only to a single numeric directive.
  ///
  /// A composite expands into multiple items and has no single field to pad. Check padding
  /// before expanding so lenient mode can return the rejected source text without queuing part
  /// of a composite. The alternate modifier is reserved for the permissive offset parser.
  fn modified_directive(&mut self, specifier: char, padding: Option<Pad>, alternate: bool, rest: &mut Chars<'_>) -> Option<Item<'a>> {
    if alternate && specifier != 'z' {
      return None;
    }
    if let Some(expansion) = Self::composite(
      specifier,
      #[cfg(feature = "unstable-locales")]
      self.locale,
    ) {
      return padding.is_none().then(|| self.expand(&expansion));
    }
    let field = Self::directive(specifier, alternate, rest)?;
    let Some(pad) = padding else { return Some(field) };
    if let Item::Numeric(kind, _) = field {
      Some(Item::Numeric(kind, pad))
    } else {
      None
    }
  }

  /// Decode a single field. For an invalid fraction, consume its attempted suffix so lenient
  /// parsing retains exactly the characters that made up the invalid directive.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps directive decoding and attempted suffix consumption separate from padding and composite validation"
  )]
  fn directive(specifier: char, alternate: bool, rest: &mut Chars<'_>) -> Option<Item<'static>> {
    if let Some(number) = Self::numeric_directive(specifier) {
      return Some(number);
    }
    Some(match specifier {
      'A' => fixed(Fixed::LongWeekdayName),
      'B' => fixed(Fixed::LongMonthName),
      'P' => fixed(Fixed::LowerAmPm),
      'Z' => fixed(Fixed::TimezoneName),
      'a' => fixed(Fixed::ShortWeekdayName),
      'b' | 'h' => fixed(Fixed::ShortMonthName),
      'n' => Item::Space("\n"),
      'p' => fixed(Fixed::UpperAmPm),
      't' => Item::Space("\t"),
      'z' if alternate => internal_fixed(InternalInternal::TimezoneOffsetPermissive),
      'z' => fixed(Fixed::TimezoneOffset),
      '+' => fixed(Fixed::RFC3339),
      ':' => {
        let (tail, kind) = [
          ("::z", Fixed::TimezoneOffsetTripleColon),
          (":z", Fixed::TimezoneOffsetDoubleColon),
          ("z", Fixed::TimezoneOffsetColon),
        ]
        .into_iter()
        .find_map(|(suffix, kind)| rest.as_str().strip_prefix(suffix).map(|tail| (tail, kind)))?;
        *rest = tail.chars();
        fixed(kind)
      }
      '.' | '3' | '6' | '9' => {
        let dotted = specifier == '.';
        let width = if dotted { rest.next()? } else { specifier };
        let (with_point, without_point) = match width {
          'f' if dotted => return Some(fixed(Fixed::Nanosecond)),
          '3' => (Fixed::Nanosecond3, InternalInternal::Nanosecond3NoDot),
          '6' => (Fixed::Nanosecond6, InternalInternal::Nanosecond6NoDot),
          '9' => (Fixed::Nanosecond9, InternalInternal::Nanosecond9NoDot),
          _ => return None,
        };
        if rest.next()? != 'f' {
          return None;
        }
        if dotted {
          fixed(with_point)
        } else {
          internal_fixed(without_point)
        }
      }
      '%' => Item::Literal("%"),
      _ => return None,
    })
  }

  /// Map an integer directive to its numeric field and default padding.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps numeric field and default padding lookup declarative, independent of suffix-consuming directives"
  )]
  const fn numeric_directive(specifier: char) -> Option<Item<'static>> {
    Some(match specifier {
      'C' => num0(Numeric::YearDiv100),
      'G' => num0(Numeric::IsoYear),
      'H' => num0(Numeric::Hour),
      'I' => num0(Numeric::Hour12),
      'M' => num0(Numeric::Minute),
      'S' => num0(Numeric::Second),
      'U' => num0(Numeric::WeekFromSun),
      'V' => num0(Numeric::IsoWeek),
      'W' => num0(Numeric::WeekFromMon),
      'Y' => num0(Numeric::Year),
      'd' => num0(Numeric::Day),
      'e' => nums(Numeric::Day),
      'f' => num0(Numeric::Nanosecond),
      'g' => num0(Numeric::IsoYearMod100),
      'j' => num0(Numeric::Ordinal),
      'k' => nums(Numeric::Hour),
      'l' => nums(Numeric::Hour12),
      'm' => num0(Numeric::Month),
      'q' => num(Numeric::Quarter),
      's' => num(Numeric::Timestamp),
      'u' => num(Numeric::WeekdayFromMon),
      'w' => num(Numeric::NumDaysFromSun),
      'y' => num0(Numeric::YearMod100),
      _ => return None,
    })
  }

  /// Return the exact consumed source in lenient mode, including an incomplete directive.
  fn error<'b>(&self, original: &'b str, remainder: &str) -> Item<'b> {
    if self.lenient {
      original
        .len()
        .checked_sub(remainder.len())
        .and_then(|length| original.get(..length))
        .map_or(Item::Error, Item::Literal)
    } else {
      Item::Error
    }
  }

  /// Select the expansion before mutating the iterator so a rejected padding modifier consumes just
  /// its directive.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps expansion selection separate from the iterator state changes that emit and queue the items"
  )]
  fn composite(specifier: char, #[cfg(feature = "unstable-locales")] selected_locale: Option<Locale>) -> Option<Expansion> {
    #[cfg(feature = "unstable-locales")]
    if let Some(locale) = selected_locale {
      let pattern = match specifier {
        'c' => Some(locales::d_t_fmt(locale)),
        'x' => Some(locales::d_fmt(locale)),
        'X' => Some(locales::t_fmt(locale)),
        'r' => Some(match locales::t_fmt_ampm(locale) {
          // An empty 12-hour pattern means the locale supplies only its 24-hour format.
          "" => locales::t_fmt(locale),
          am_pm => am_pm,
        }),
        _ => None,
      };
      if let Some(localized) = pattern {
        return Some(Expansion::Pattern(localized));
      }
    }
    let items = match specifier {
      'D' | 'x' => D_FMT,
      'c' => D_T_FMT,
      'F' => ISO_DATE,
      'R' => HOUR_MINUTE,
      'T' | 'X' => T_FMT,
      'r' => T_FMT_AMPM,
      'v' => DAY_SHORT_MONTH_YEAR,
      _ => return None,
    };
    Some(Expansion::Items(items))
  }

  /// Emit the first item of a composite and retain its tail for subsequent calls to `next`.
  fn expand(&mut self, expansion: &Expansion) -> Item<'a> {
    match *expansion {
      Expansion::Items(items) => match items.split_first() {
        Some((first, tail)) => {
          self.queue = tail;
          first.clone()
        }
        None => Item::Error,
      },
      #[cfg(feature = "unstable-locales")]
      Expansion::Pattern(pattern) => {
        // Locale tables supply expanded patterns. Reject a recursive directive before entering it.
        if !self.locale_str.is_empty() {
          return Item::Error;
        }
        self.locale_str = pattern;
        self.next_locale_item().unwrap_or(Item::Error)
      }
    }
  }

  /// Advance inside the current locale pattern while retaining the user's format string.
  #[cfg(feature = "unstable-locales")]
  fn next_locale_item(&mut self) -> Option<Item<'a>> {
    let (tail, localized) = self.parse_next_item(self.locale_str)?;
    self.locale_str = tail;
    Some(localized)
  }
}

impl<'a> Iterator for StrftimeItems<'a> {
  type Item = Item<'a>;

  fn next(&mut self) -> Option<Item<'a>> {
    // We have items queued to return from a specifier composed of multiple formatting items.
    if let Some((queued, remainder)) = self.queue.split_first() {
      self.queue = remainder;
      return Some(queued.clone());
    }

    // We are in the middle of parsing the localized formatting string of a specifier.
    #[cfg(feature = "unstable-locales")]
    if let Some(localized) = self.next_locale_item() {
      return Some(localized);
    }

    // Normal: we are parsing the formatting string.
    let (remainder, directive) = self.parse_next_item(self.remainder)?;
    self.remainder = remainder;
    Some(directive)
  }
}

/// Numerical month, day and two-digit year.
static D_FMT: &[Item<'static>] = &[
  num0(Numeric::Month),
  Item::Literal("/"),
  num0(Numeric::Day),
  Item::Literal("/"),
  num0(Numeric::YearMod100),
];
/// Default weekday, date, time and year.
static D_T_FMT: &[Item<'static>] = &[
  fixed(Fixed::ShortWeekdayName),
  Item::Space(" "),
  fixed(Fixed::ShortMonthName),
  Item::Space(" "),
  nums(Numeric::Day),
  Item::Space(" "),
  num0(Numeric::Hour),
  Item::Literal(":"),
  num0(Numeric::Minute),
  Item::Literal(":"),
  num0(Numeric::Second),
  Item::Space(" "),
  num0(Numeric::Year),
];
/// Default 24-hour time including seconds.
static T_FMT: &[Item<'static>] = &[
  num0(Numeric::Hour),
  Item::Literal(":"),
  num0(Numeric::Minute),
  Item::Literal(":"),
  num0(Numeric::Second),
];
/// Default 12-hour time including seconds and the meridiem.
static T_FMT_AMPM: &[Item<'static>] = &[
  num0(Numeric::Hour12),
  Item::Literal(":"),
  num0(Numeric::Minute),
  Item::Literal(":"),
  num0(Numeric::Second),
  Item::Space(" "),
  fixed(Fixed::UpperAmPm),
];

/// ISO year-month-day date.
static ISO_DATE: &[Item<'static>] = &[
  num0(Numeric::Year),
  Item::Literal("-"),
  num0(Numeric::Month),
  Item::Literal("-"),
  num0(Numeric::Day),
];
/// 24-hour time without seconds.
static HOUR_MINUTE: &[Item<'static>] = &[num0(Numeric::Hour), Item::Literal(":"), num0(Numeric::Minute)];
/// Space-padded day with abbreviated month name and full year.
static DAY_SHORT_MONTH_YEAR: &[Item<'static>] = &[
  nums(Numeric::Day),
  Item::Literal("-"),
  fixed(Fixed::ShortMonthName),
  Item::Literal("-"),
  num0(Numeric::Year),
];

#[cfg(test)]
mod tests {
  #[cfg(feature = "alloc")]
  use super::super::DisplayReading;
  use super::StrftimeItems;
  #[cfg(feature = "alloc")]
  use crate::DateTime;
  #[cfg(feature = "alloc")]
  use crate::FixedOffset;
  use crate::format::Fixed;
  use crate::format::InternalInternal;
  use crate::format::Item;
  use crate::format::Item::Literal;
  use crate::format::Item::Space;
  #[cfg(feature = "unstable-locales")]
  use crate::format::Locale;
  use crate::format::Numeric::*;
  use crate::format::fixed;
  use crate::format::internal_fixed;
  use crate::format::num;
  use crate::format::num0;
  use crate::format::nums;

  /// A format string and the independent reference tokens for its full input.
  type TokenExample = (&'static str, &'static [Item<'static>]);
  /// Original input, reference sequence, and the actual unmodified iterator output.
  type Tokens = (TokenExample, Vec<Item<'static>>);
  /// A failure retains both token sequences and the source spelling.
  type TokenFailure = strict_test_support::PredicateFailure<Tokens>;

  /// Compare each raw lexer result with its reference, including alternative segmentations.
  fn check_tokens(samples: &'static [TokenExample], equal: bool) -> Result<Vec<Tokens>, TokenFailure> {
    samples
      .iter()
      .map(|&(source, reference)| {
        let tokens: Vec<_> = StrftimeItems::new(source).collect();
        strict_test_support::ensure_that(
          ((source, reference), tokens),
          "the lexer preserves literal and directive boundaries",
          |&((_, expected), ref actual)| (actual.as_slice() == expected) == equal,
        )
      })
      .collect()
  }

  /// Expected token boundaries for adjacent Unicode literals and whitespace.
  static LITERAL_TOKENS: &[TokenExample] = &[
    ("", &[]),
    (" ", &[Space(" ")]),
    ("  ", &[Space("  ")]),
    ("a", &[Literal("a")]),
    ("ab", &[Literal("ab")]),
    ("\u{1f63d}", &[Literal("\u{1f63d}")]),
    ("a\u{1f63d}", &[Literal("a\u{1f63d}")]),
    ("\u{1f63d}a", &[Literal("\u{1f63d}a")]),
    (" \u{1f63d}", &[Space(" "), Literal("\u{1f63d}")]),
    ("\u{1f63d} ", &[Literal("\u{1f63d}"), Space(" ")]),
    ("\u{1f63d}\u{1f63d}", &[Literal("\u{1f63d}\u{1f63d}")]),
    (" \t\n\r ", &[Space(" \t\n\r ")]),
    ("hello?", &[Literal("hello?")]),
    ("a  b\t\nc", &[Literal("a"), Space("  "), Literal("b"), Space("\t\n"), Literal("c")]),
    ("\u{1f63d}   ", &[Literal("\u{1f63d}"), Space("   ")]),
    ("\u{1f63d}\u{1f63d}\u{1f63d}", &[Literal("\u{1f63d}\u{1f63d}\u{1f63d}")]),
    ("\u{1f63d}\u{1f63d} \u{1f63d}", &[
      Literal("\u{1f63d}\u{1f63d}"),
      Space(" "),
      Literal("\u{1f63d}"),
    ]),
    ("\u{1f63d}\u{1f63d}a \u{1f63d}", &[
      Literal("\u{1f63d}\u{1f63d}a"),
      Space(" "),
      Literal("\u{1f63d}"),
    ]),
    ("\u{1f63d}\u{1f63d}a b\u{1f63d}", &[
      Literal("\u{1f63d}\u{1f63d}a"),
      Space(" "),
      Literal("b\u{1f63d}"),
    ]),
    ("\u{1f63d}\u{1f63d}a b\u{1f63d}c", &[
      Literal("\u{1f63d}\u{1f63d}a"),
      Space(" "),
      Literal("b\u{1f63d}c"),
    ]),
    ("\u{1f63d}\u{1f63d}   ", &[Literal("\u{1f63d}\u{1f63d}"), Space("   ")]),
    ("\u{1f63d}\u{1f63d}   \u{1f63d}", &[
      Literal("\u{1f63d}\u{1f63d}"),
      Space("   "),
      Literal("\u{1f63d}"),
    ]),
    ("   \u{1f63d}", &[Space("   "), Literal("\u{1f63d}")]),
    ("   \u{1f63d} ", &[Space("   "), Literal("\u{1f63d}"), Space(" ")]),
    ("   \u{1f63d} \u{1f63d}", &[
      Space("   "),
      Literal("\u{1f63d}"),
      Space(" "),
      Literal("\u{1f63d}"),
    ]),
    ("   \u{1f63d} \u{1f63d} ", &[
      Space("   "),
      Literal("\u{1f63d}"),
      Space(" "),
      Literal("\u{1f63d}"),
      Space(" "),
    ]),
    ("   \u{1f63d}  \u{1f63d} ", &[
      Space("   "),
      Literal("\u{1f63d}"),
      Space("  "),
      Literal("\u{1f63d}"),
      Space(" "),
    ]),
    ("   \u{1f63d}  \u{1f63d}\u{1f63d} ", &[
      Space("   "),
      Literal("\u{1f63d}"),
      Space("  "),
      Literal("\u{1f63d}\u{1f63d}"),
      Space(" "),
    ]),
    ("   \u{1f63d}\u{1f63d}", &[Space("   "), Literal("\u{1f63d}\u{1f63d}")]),
    ("   \u{1f63d}\u{1f63d} ", &[Space("   "), Literal("\u{1f63d}\u{1f63d}"), Space(" ")]),
    ("   \u{1f63d}\u{1f63d}    ", &[
      Space("   "),
      Literal("\u{1f63d}\u{1f63d}"),
      Space("    "),
    ]),
    (" \u{1f63d}\u{1f63d}    ", &[
      Space(" "),
      Literal("\u{1f63d}\u{1f63d}"),
      Space("    "),
    ]),
    (" \u{1f63d} \u{1f63d}\u{1f63d}    ", &[
      Space(" "),
      Literal("\u{1f63d}"),
      Space(" "),
      Literal("\u{1f63d}\u{1f63d}"),
      Space("    "),
    ]),
    (
      " \u{1f63d} \u{1f63d}\u{306f}\u{3044}\u{1f63d}    \u{30cf}\u{30f3}\u{30d0}\u{30fc}\u{30ac}\u{30fc}",
      &[
        Space(" "),
        Literal("\u{1f63d}"),
        Space(" "),
        Literal("\u{1f63d}\u{306f}\u{3044}\u{1f63d}"),
        Space("    "),
        Literal("\u{30cf}\u{30f3}\u{30d0}\u{30fc}\u{30ac}\u{30fc}"),
      ],
    ),
  ];

  #[test]
  fn groups_adjacent_unicode_literals_and_whitespace() -> Result<(), TokenFailure> {
    check_tokens(LITERAL_TOKENS, true).map(drop)
  }

  /// Token sequences that would split or shorten a literal run incorrectly.
  static DISTINCT_TOKENS: &[TokenExample] = &[
    ("  ", &[Space(" "), Space(" ")]),
    ("\u{1f63d}\u{1f63d}", &[Literal("\u{1f63d}")]),
    ("\u{1f63d}", &[Literal("\u{1f63d}\u{1f63d}")]),
    ("\u{1f63d}\u{1f63d}", &[Literal("\u{1f63d}\u{1f63d}"), Literal("\u{1f63d}")]),
  ];

  #[test]
  fn preserves_token_lengths_and_boundaries() -> Result<(), TokenFailure> {
    check_tokens(DISTINCT_TOKENS, false).map(drop)
  }

  /// Expected expansions for directives, explicit padding, and escaped percent signs.
  static DIRECTIVE_TOKENS: &[TokenExample] = &[
    ("100%%", &[Literal("100"), Literal("%")]),
    ("100%% ok", &[Literal("100"), Literal("%"), Space(" "), Literal("ok")]),
    ("%%PDF-1.0", &[Literal("%"), Literal("PDF-1.0")]),
    ("%Y-%m-%d", &[num0(Year), Literal("-"), num0(Month), Literal("-"), num0(Day)]),
    ("%%\u{1f63d}%%\u{1f63d}", &[
      Literal("%"),
      Literal("\u{1f63d}"),
      Literal("%"),
      Literal("\u{1f63d}"),
    ]),
    ("%Y--%m", &[num0(Year), Literal("--"), num0(Month)]),
    ("100%%\u{1f63d}", &[Literal("100"), Literal("%"), Literal("\u{1f63d}")]),
    ("100%%\u{1f63d}%%a", &[
      Literal("100"),
      Literal("%"),
      Literal("\u{1f63d}"),
      Literal("%"),
      Literal("a"),
    ]),
    ("\u{1f63d}100%%", &[Literal("\u{1f63d}100"), Literal("%")]),
    ("%m %d", &[num0(Month), Space(" "), num0(Day)]),
    ("%%", &[Literal("%")]),
    ("%a", &[fixed(Fixed::ShortWeekdayName)]),
    ("%aa", &[fixed(Fixed::ShortWeekdayName), Literal("a")]),
    ("%%%%", &[Literal("%"), Literal("%")]),
    ("%%%%\u{30cf}\u{30f3}\u{30d0}\u{30fc}\u{30ac}\u{30fc}", &[
      Literal("%"),
      Literal("%"),
      Literal("\u{30cf}\u{30f3}\u{30d0}\u{30fc}\u{30ac}\u{30fc}"),
    ]),
    ("%-j", &[num(Ordinal)]),
    ("%0j", &[num0(Ordinal)]),
    ("%_j", &[nums(Ordinal)]),
    ("%-e", &[num(Day)]),
    ("%0e", &[num0(Day)]),
    ("%_e", &[nums(Day)]),
    ("%z", &[fixed(Fixed::TimezoneOffset)]),
    ("%:z", &[fixed(Fixed::TimezoneOffsetColon)]),
    ("%Z", &[fixed(Fixed::TimezoneName)]),
    ("%ZZZZ", &[fixed(Fixed::TimezoneName), Literal("ZZZ")]),
    ("%Z\u{1f63d}", &[fixed(Fixed::TimezoneName), Literal("\u{1f63d}")]),
    ("%#z", &[internal_fixed(InternalInternal::TimezoneOffsetPermissive)]),
    ("[%F]", &[
      Literal("["),
      num0(Year),
      Literal("-"),
      num0(Month),
      Literal("-"),
      num0(Day),
      Literal("]"),
    ]),
  ];

  #[test]
  fn expands_directives_padding_and_escaped_percent() -> Result<(), TokenFailure> {
    check_tokens(DIRECTIVE_TOKENS, true).map(drop)
  }

  #[test]
  fn malformed_directives_remain_visible_in_the_token_stream() -> crate::PredicateTest<(&'static str, Vec<Item<'static>>)> {
    [
      "%", "%%%", "%%a%", "%\u{1f63d}", "%\u{1f63d}\u{1f63d}", "foo%?", "bar%42", "quux% +", "%.Z", "%:Z", "%-Z", "%0Z", "%_Z", "%.j",
      "%:j", "%.e", "%:e", "%#m",
    ]
    .into_iter()
    .try_for_each(|source| {
      let items: Vec<_> = StrftimeItems::new(source).collect();
      strict_test_support::ensure_that(
        (source, items),
        "an invalid directive yields an error item even after a valid prefix",
        |case| case.1.contains(&Item::Error),
      )
      .map(drop)
      .map_err(Box::new)
    })
  }

  /// Documented directives and their expected spellings for the UTC+09:30 leap-second fixture.
  #[cfg(feature = "alloc")]
  const DOCUMENTED_DIRECTIVES: &[(&str, &str)] = &[
    ("%Y", "2001"),
    ("%C", "20"),
    ("%y", "01"),
    ("%q", "3"),
    ("%m", "07"),
    ("%b", "Jul"),
    ("%B", "July"),
    ("%h", "Jul"),
    ("%d", "08"),
    ("%e", " 8"),
    ("%a", "Sun"),
    ("%A", "Sunday"),
    ("%w", "0"),
    ("%u", "7"),
    ("%U", "27"),
    ("%W", "27"),
    ("%G", "2001"),
    ("%g", "01"),
    ("%V", "27"),
    ("%j", "189"),
    ("%D", "07/08/01"),
    ("%x", "07/08/01"),
    ("%F", "2001-07-08"),
    ("%v", " 8-Jul-2001"),
    ("%H", "00"),
    ("%k", " 0"),
    ("%I", "12"),
    ("%l", "12"),
    ("%P", "am"),
    ("%p", "AM"),
    ("%M", "34"),
    ("%S", "60"),
    ("%f", "026490708"),
    ("%.f", ".026490708"),
    ("%.3f", ".026"),
    ("%.6f", ".026490"),
    ("%.9f", ".026490708"),
    ("%3f", "026"),
    ("%6f", "026490"),
    ("%9f", "026490708"),
    ("%R", "00:34"),
    ("%T", "00:34:60"),
    ("%X", "00:34:60"),
    ("%r", "12:34:60 AM"),
    ("%z", "+0930"),
    ("%:z", "+09:30"),
    ("%::z", "+09:30:00"),
    ("%:::z", "+09"),
    ("%c", "Sun Jul  8 00:34:60 2001"),
    ("%+", "2001-07-08T00:34:60.026490708+09:30"),
    ("%s", "994518299"),
    ("%t", "\t"),
    ("%n", "\n"),
    ("%%", "%"),
    ("  %Y%d%m%%%%%t%H%M%S\t", "  20010807%%\t003460\t"),
    ("  %Y%d%m%%%%%t%H:%P:%M%S%:::z\t", "  20010807%%\t00:am:3460+09\t"),
    ("%_d", " 8"),
    ("%_H", " 0"),
    ("%_I", "12"),
  ];

  /// Observed directive spellings, explicit parser outcomes, and the fixture instant.
  #[cfg(feature = "alloc")]
  type DocumentedReadings = (
    Vec<Rendering>,
    [crate::ParseResult<DateTime<FixedOffset>>; 3],
    Option<DateTime<FixedOffset>>,
  );

  #[test]
  #[cfg(feature = "alloc")]
  fn test_strftime_docs() -> crate::PredicateTest<DocumentedReadings> {
    use crate::Timelike as _;

    let instant = leap_fixture();
    let mut renderings: Vec<_> = DOCUMENTED_DIRECTIVES
      .iter()
      .copied()
      .map(|(pattern, expected)| {
        (
          pattern,
          instant.map(|reading| DisplayReading::record(&reading.format_with_pattern(pattern))),
          expected,
        )
      })
      .collect();
    let micros = instant.and_then(|reading| reading.with_nanosecond(1_026_490_000));
    renderings.push((
      "%.f",
      micros.map(|reading| DisplayReading::record(&reading.format_with_pattern("%.f"))),
      ".026490",
    ));
    renderings.push((
      "%+",
      micros.map(|reading| DisplayReading::record(&reading.format_with_pattern("%+"))),
      "2001-07-08T00:34:60.026490+09:30",
    ));
    renderings.push((
      "%+",
      instant.map(|reading| DisplayReading::record(&reading.to_utc().format_with_pattern("%+"))),
      "2001-07-07T15:04:60.026490708+00:00",
    ));
    let aliases = [
      "2001-07-07T15:04:60.026490708Z",
      "2001-07-07T15:04:60.026490708UTC",
      "2001-07-07t15:04:60.026490708utc",
    ]
    .map(|input| DateTime::parse_from_str(input, "%+"));
    strict_test_support::ensure_that(
      (renderings, aliases, instant),
      "documented calendar and clock spellings and UTC aliases",
      |&(ref rows, ref parsed, reference)| {
        let Some(expected) = reference else { return false };
        rows.iter().all(rendering_agrees)
          && parsed.iter().all(|reading| {
            reading
              .as_ref()
              .is_ok_and(|utc| *utc == expected && utc.offset().local_minus_utc() == 0)
          })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Documented format directive, observed text, and its expected spelling.
  #[cfg(feature = "alloc")]
  type Rendering = (&'static str, Option<DisplayReading>, &'static str);

  /// Check a documented spelling without accepting missing fixture fields.
  #[cfg(feature = "alloc")]
  #[allow(
    clippy::single_call_fn,
    reason = "shares the check for documented rendered text across the baseline and feature-gated localized examples"
  )]
  fn rendering_agrees(&(_, ref reading, expected): &Rendering) -> bool {
    reading.as_ref().is_some_and(|written| written.matches(expected))
  }

  /// The leap second used by the strftime reference in its original UTC+09:30 zone.
  #[cfg(feature = "alloc")]
  fn leap_fixture() -> Option<DateTime<FixedOffset>> {
    use crate::zoned_reading;
    FixedOffset::east_opt(34_200).and_then(|zone| zoned_reading(&zone, (2001, 7, 8), (0, 34, 59, 1_026_490_708)).single())
  }

  #[test]
  #[cfg(all(feature = "unstable-locales", feature = "alloc"))]
  fn test_strftime_docs_localized() -> Result<(), strict_test_support::PredicateFailure<Vec<Rendering>>> {
    let instant = leap_fixture();
    let datetime_patterns = [
      ("%b", Locale::fr_BE, "jui"),
      ("%B", Locale::fr_BE, "juillet"),
      ("%h", Locale::fr_BE, "jui"),
      ("%a", Locale::fr_BE, "dim"),
      ("%A", Locale::fr_BE, "dimanche"),
      ("%D", Locale::fr_BE, "07/08/01"),
      ("%x", Locale::fr_BE, "08/07/01"),
      ("%F", Locale::fr_BE, "2001-07-08"),
      ("%v", Locale::fr_BE, " 8-jui-2001"),
      ("%P", Locale::fr_BE, ""),
      ("%p", Locale::fr_BE, ""),
      ("%R", Locale::fr_BE, "00:34"),
      ("%T", Locale::fr_BE, "00:34:60"),
      ("%X", Locale::fr_BE, "00:34:60"),
      ("%r", Locale::fr_BE, "00:34:60"),
      ("%c", Locale::fr_BE, "dim 08 jui 2001 00:34:60 +09:30"),
      ("%b", Locale::ko_KR, " 7\u{c6d4}"),
      ("%B", Locale::ko_KR, "7\u{c6d4}"),
      ("%h", Locale::ko_KR, " 7\u{c6d4}"),
      ("%a", Locale::ko_KR, "\u{c77c}"),
      ("%A", Locale::ko_KR, "\u{c77c}\u{c694}\u{c77c}"),
      ("%D", Locale::ko_KR, "07/08/01"),
      ("%x", Locale::ko_KR, "2001\u{b144} 07\u{c6d4} 08\u{c77c}"),
      ("%F", Locale::ko_KR, "2001-07-08"),
      ("%v", Locale::ko_KR, " 8- 7\u{c6d4}-2001"),
      ("%r", Locale::ko_KR, "\u{c624}\u{c804} 12\u{c2dc} 34\u{bd84} 60\u{cd08}"),
      (
        "%c",
        Locale::ko_KR,
        "2001\u{b144} 07\u{c6d4} 08\u{c77c} (\u{c77c}) \u{c624}\u{c804} 12\u{c2dc} 34\u{bd84} 60\u{cd08}",
      ),
      ("%b", Locale::ja_JP, " 7\u{6708}"),
      ("%B", Locale::ja_JP, "7\u{6708}"),
      ("%h", Locale::ja_JP, " 7\u{6708}"),
      ("%a", Locale::ja_JP, "\u{65e5}"),
      ("%A", Locale::ja_JP, "\u{65e5}\u{66dc}\u{65e5}"),
      ("%D", Locale::ja_JP, "07/08/01"),
      ("%x", Locale::ja_JP, "2001\u{5e74}07\u{6708}08\u{65e5}"),
      ("%F", Locale::ja_JP, "2001-07-08"),
      ("%v", Locale::ja_JP, " 8- 7\u{6708}-2001"),
      ("%r", Locale::ja_JP, "\u{5348}\u{524d}12\u{6642}34\u{5206}60\u{79d2}"),
      (
        "%c",
        Locale::ja_JP,
        "2001\u{5e74}07\u{6708}08\u{65e5} 00\u{6642}34\u{5206}60\u{79d2}",
      ),
    ];
    let calendar_patterns = [
      ("%b", Locale::de_DE, "Jul"),
      ("%B", Locale::de_DE, "Juli"),
      ("%h", Locale::de_DE, "Jul"),
      ("%a", Locale::de_DE, "So"),
      ("%A", Locale::de_DE, "Sonntag"),
      ("%D", Locale::de_DE, "07/08/01"),
      ("%x", Locale::de_DE, "08.07.2001"),
      ("%F", Locale::de_DE, "2001-07-08"),
      ("%v", Locale::de_DE, " 8-Jul-2001"),
    ];
    let wall = instant.and_then(|reading| reading.date_naive());
    let rows = datetime_patterns
      .into_iter()
      .map(|(pattern, locale, expected)| {
        (
          pattern,
          instant.map(|reading| DisplayReading::record(&reading.format_localized(pattern, locale))),
          expected,
        )
      })
      .chain(calendar_patterns.into_iter().map(|(pattern, locale, expected)| {
        (
          pattern,
          wall.map(|day| DisplayReading::record(&day.format_localized(pattern, locale))),
          expected,
        )
      }))
      .collect::<Vec<_>>();
    strict_test_support::ensure_that(rows, "localized names, meridiems and composite date formats", |readings| {
      readings.iter().all(rendering_agrees)
    })
    .map(drop)
  }

  /// Ensure parsing a timestamp with the parse-only stftime formatter "%#z" does
  /// not cause a panic.
  ///
  /// See <https://github.com/chronotope/chrono/issues/1139>.
  #[test]
  #[cfg(feature = "alloc")]
  fn test_parse_only_timezone_offset_permissive_no_panic() -> crate::PredicateTest<Option<DisplayReading>> {
    use core::fmt;

    let output = leap_fixture().map(|instant| DisplayReading::record(&instant.format_with_pattern("%#z")));
    strict_test_support::ensure_that(output, "formatting the parse-only directive reports the writer error", |reading| {
      reading.as_ref().is_some_and(|written| written.result == Err(fmt::Error))
    })
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(all(feature = "unstable-locales", feature = "alloc"))]
  fn test_strftime_localized_time() -> Result<(), strict_test_support::PredicateFailure<Vec<Rendering>>> {
    use crate::TimeZone as _;
    use crate::Utc;

    let pairs = [
      (Locale::nl_NL, ["06:54:32", "18:54:32"]),
      (Locale::en_US, ["06:54:32 AM", "06:54:32 PM"]),
      (Locale::hy_AM, ["06:54:32", "18:54:32"]),
      (Locale::chr_US, [
        "06:54:32 \u{13cc}\u{13be}\u{13b4}",
        "06:54:32 \u{13d2}\u{13af}\u{13f1}\u{13a2}\u{13d7}\u{13e2}",
      ]),
    ];
    let rows = pairs
      .into_iter()
      .flat_map(|(locale, expected)| {
        [6, 18].into_iter().zip(expected).map(move |(hour, text)| {
          (
            "%X",
            Utc
              .with_ymd_and_hms(2024, 2, 9, hour, 54, 32)
              .single()
              .map(|instant| DisplayReading::record(&instant.format_localized("%X", locale))),
            text,
          )
        })
      })
      .collect::<Vec<_>>();
    strict_test_support::ensure_that(rows, "morning and evening follow each locale's time format", |readings| {
      readings.iter().all(rendering_agrees)
    })
    .map(drop)
  }

  #[test]
  #[cfg(all(
    feature = "unstable-locales",
    any(target_pointer_width = "32", target_pointer_width = "64")
  ))]
  fn test_type_sizes() -> crate::ComparisonTest<[usize; 3]> {
    let sizes = [size_of::<Item<'_>>(), size_of::<StrftimeItems<'_>>(), size_of::<Locale>()];
    let word = size_of::<usize>();
    strict_test_support::ensure_eq(
      sizes,
      [word.saturating_mul(3), word.saturating_mul(7), 2],
      "format items and localized iterators keep their word-sized layouts",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(any(feature = "alloc", feature = "std"))]
  fn test_strftime_parse() -> crate::PredicateTest<[ParsedRendering; 2]> {
    use crate::TimeZone as _;
    use crate::Utc;

    let instant = Utc.with_ymd_and_hms(2014, 5, 7, 12, 34, 56).single();
    let cases = [
      (StrftimeItems::new("%Y-%m-%dT%H:%M:%S%z"), "2014-05-07T12:34:56+0000"),
      (
        StrftimeItems::new_lenient("%Y-%m-%dT%H:%M:%S%z%Q%.2f%%%"),
        "2014-05-07T12:34:56+0000%Q%.2f%%",
      ),
    ];
    let readings = cases.map(|(items, expected)| {
      let text = items
        .parse()
        .map(|directives| instant.map(|reading| DisplayReading::record(&reading.format_with_items(directives.iter()))));
      (text, expected)
    });
    strict_test_support::ensure_that(readings, "strict and lenient items preserve their documented formatting", |rows| {
      rows.iter().all(|&(ref text, expected)| {
        text
          .as_ref()
          .is_ok_and(|rendered| rendered.as_ref().is_some_and(|written| written.matches(expected)))
      })
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// Parsed directives that survive the lifetime of the source format string.
  #[cfg(feature = "alloc")]
  type OwnedDirectives = crate::ParseResult<Vec<Item<'static>>>;

  #[cfg(feature = "alloc")]
  #[test]
  fn owned_patterns_preserve_text_and_follow_the_selected_lexer_mode() -> crate::ComparisonTest<[OwnedDirectives; 3]> {
    use super::super::BAD_FORMAT;

    let readings = {
      let format = String::from("log %Y");
      let unknown = String::from("%Q");
      [
        StrftimeItems::new(&format)
          .parse_to_owned()
          .map(|directives| directives.into_iter().map(Item::into_owned).collect()),
        StrftimeItems::new_lenient(&unknown).parse_to_owned(),
        StrftimeItems::new(&unknown).parse_to_owned(),
      ]
    };
    let expected = [
      Ok(vec![Item::OwnedLiteral("log".into()), Item::OwnedSpace(" ".into()), num0(Year)]),
      Ok(vec![Item::OwnedLiteral("%Q".into())]),
      Err(BAD_FORMAT),
    ];
    strict_test_support::ensure_eq(
      readings,
      expected,
      "owned directives survive the source string and retain literal or error semantics",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Directive parsing and subsequent writing with an independent expected spelling.
  #[cfg(feature = "alloc")]
  type ParsedRendering = (crate::ParseResult<Option<DisplayReading>>, &'static str);

  /// An invalid width must advance the lexer and preserve the remainder.
  #[test]
  fn invalid_width_advances_to_the_following_literal() -> crate::ComparisonTest<[Option<Item<'static>>; 3]> {
    let mut items = StrftimeItems::new("%2f");
    strict_test_support::ensure_eq(
      [items.next(), items.next(), items.next()],
      [Some(Item::Error), Some(Literal("f")), None],
      "an invalid directive consumes its width",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Reject the whole padded shorthand without leaking pending items into the user's format.
  #[test]
  fn padded_composites_leave_the_next_directive_intact() -> crate::ComparisonTest<[Vec<Item<'static>>; 2]> {
    let source = "%_F/%H";
    strict_test_support::ensure_eq(
      [
        StrftimeItems::new(source).collect(),
        StrftimeItems::new_lenient(source).collect(),
      ],
      [vec![Item::Error, Literal("/"), num0(Hour)], vec![
        Literal("%_F"),
        Literal("/"),
        num0(Hour),
      ]],
      "strict and lenient padding errors consume exactly one directive",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn lenient_lexer_keeps_unicode_boundaries() -> crate::ComparisonTest<Vec<Item<'static>>, [Item<'static>; 4]> {
    let items = StrftimeItems::new_lenient("\u{b5}%\u{2603}\u{2003}%:z").collect::<Vec<_>>();
    strict_test_support::ensure_eq(
      items,
      [
        Literal("\u{b5}"),
        Literal("%\u{2603}"),
        Space("\u{2003}"),
        fixed(Fixed::TimezoneOffsetColon),
      ],
      "malformed Unicode directive and following whitespace keep their exact tokens",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(feature = "unstable-locales")]
  fn rejected_locale_directive_keeps_following_localized_items() -> crate::ComparisonTest<Vec<Item<'static>>> {
    use core::iter::once;

    let actual = StrftimeItems::new_with_locale("%_x%X", Locale::en_US).collect::<Vec<_>>();
    let expected = once(Item::Error).chain(StrftimeItems::new("%I:%M:%S %p")).collect::<Vec<_>>();
    strict_test_support::ensure_eq(actual, expected, "a rejected date expansion leaves the localized time intact")
      .map(drop)
      .map_err(Box::new)
  }
}
