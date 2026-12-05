// This is a part of Chrono.
// Portions copyright (c) 2015, John Nagle.
// See README.md and LICENSE.txt for details.

//! Date and time parsing routines.

use core::borrow::Borrow;
use core::str;

use super::BAD_FORMAT;
use super::Fixed;
use super::INVALID;
use super::ISO_DATE_FIELDS;
use super::ISO_TIME_FIELDS;
use super::InternalInternal;
use super::Item;
use super::Numeric;
use super::OUT_OF_RANGE;
use super::ParseError;
use super::ParseResult;
use super::Parsed;
use super::TOO_LONG;
use super::TOO_SHORT;
use super::scan;
use crate::DateTime;
use crate::FixedOffset;
use crate::Weekday;

/// Record a weekday numbered from Sunday at zero, as required by `%w`.
#[allow(
  clippy::single_call_fn,
  reason = "keeps Sunday-zero weekday conversion separate from numeric width and sign handling"
)]
fn set_weekday_with_num_days_from_sunday(parsed: &mut Parsed, number: i64) -> ParseResult<()> {
  let weekday = Weekday::from_monday_index(u32::try_from(number)?).ok_or(OUT_OF_RANGE)?;
  parsed.set_weekday(weekday.pred())
}

/// Record an ISO weekday numbered from Monday at one, as required by `%u`.
#[allow(
  clippy::single_call_fn,
  reason = "isolates conversion of the one-based ISO weekday and its rejection of zero"
)]
fn set_weekday_with_number_from_monday(parsed: &mut Parsed, number: i64) -> ParseResult<()> {
  let index = u32::try_from(number)?.checked_sub(1).ok_or(OUT_OF_RANGE)?;
  parsed.set_weekday(Weekday::from_monday_index(index).ok_or(OUT_OF_RANGE)?)
}

/// Read an RFC 2822 date into the field accumulator and return its suffix.
#[allow(
  clippy::single_call_fn,
  reason = "isolates RFC 2822's date order, legacy fields and trailing comments from format-item dispatch"
)]
fn parse_rfc2822<'input>(parsed: &mut Parsed, input: &'input str) -> ParseResult<&'input str> {
  // an adapted RFC 2822 syntax from Section 3.3 and 4.3:
  //
  // c-char      = <any char except '(', ')' and '\\'>
  // c-escape    = "\" <any char>
  // comment     = "(" *(comment / c-char / c-escape) ")" *S
  // date-time   = [ day-of-week "," ] date 1*S time *S *comment
  // day-of-week = *S day-name *S
  // day-name    = "Mon" / "Tue" / "Wed" / "Thu" / "Fri" / "Sat" / "Sun"
  // date        = day month year
  // day         = *S 1*2DIGIT *S
  // month       = 1*S month-name 1*S
  // month-name  = "Jan" / "Feb" / "Mar" / "Apr" / "May" / "Jun" /
  //               "Jul" / "Aug" / "Sep" / "Oct" / "Nov" / "Dec"
  // year        = *S 2*DIGIT *S
  // time        = time-of-day 1*S zone
  // time-of-day = hour ":" minute [ ":" second ]
  // hour        = *S 2DIGIT *S
  // minute      = *S 2DIGIT *S
  // second      = *S 2DIGIT *S
  // zone        = ( "+" / "-" ) 4DIGIT /
  //               "UT" / "GMT" /                  ; same as +0000
  //               "EST" / "CST" / "MST" / "PST" / ; same as -0500 to -0800
  //               "EDT" / "CDT" / "MDT" / "PDT" / ; same as -0400 to -0700
  //               1*(%d65-90 / %d97-122)          ; same as -0000
  //
  // some notes:
  //
  // - quoted characters can be in any mixture of lower and upper cases.
  //
  // - we do not recognize a folding white space (FWS) or comment (CFWS). for our purposes, instead,
  //   we accept any sequence of Unicode white space characters (denoted here to `S`). For comments,
  //   we accept any text within parentheses while respecting escaped parentheses. Any actual RFC
  //   2822 parser is expected to parse FWS and/or CFWS themselves and replace it with a single SP
  //   (`%x20`); this is legitimate.
  //
  // - two-digit year < 50 should be interpreted by adding 2000. two-digit year >= 50 or three-digit
  //   year should be interpreted by adding 1900. note that four-or-more-digit years less than 1000
  //   are *never* affected by this rule.
  //
  // - mismatching day-of-week is always an error, which is consistent to Chrono's own rules.
  //
  // - zones can range from `-9959` to `+9959`, but `FixedOffset` does not support offsets larger
  //   than 24 hours. this is not *that* problematic since we do not directly go to a `DateTime` so
  //   one can recover the offset information from `Parsed` anyway.

  let text = input.trim_start();
  let calendar = if let Ok((after_weekday, weekday)) = scan::short_weekday(text) {
    let following = after_weekday.strip_prefix(',').ok_or(INVALID)?;
    parsed.set_weekday(weekday)?;
    following.trim_start()
  } else {
    text
  };
  let after_day = store_field(scan::number(calendar, 1, 2), |day| parsed.set_day(day))?;
  let after_month = store_field(scan::short_month(scan::space(after_day)?), |month| {
    parsed.set_month(i64::from(month.number_from_month()))
  })?;
  let year_input = scan::space(after_month)?;
  let (after_year, digits) = scan::number(year_input, 2, usize::MAX)?;
  // The obsolete mail format gives two- and three-digit fields a century adjustment.
  // Four or more digits denote the literal year, even when their value is below 1000.
  let year = match (year_input.len().saturating_sub(after_year.len()), digits) {
    (2, 0..=49) => digits.saturating_add(2000),
    (2, 50..=99) | (3, _) => digits.saturating_add(1900),
    _ => digits,
  };
  parsed.set_year(year)?;

  let after_hour = store_field(scan::number(scan::space(after_year)?, 2, 2), |hour| parsed.set_hour(hour))?;
  let minute_input = scan::char(after_hour.trim_start(), ':')?.trim_start();
  let after_minute = store_field(scan::number(minute_input, 2, 2), |minute| parsed.set_minute(minute))?;
  let after_time = match after_minute.trim_start().strip_prefix(':') {
    Some(seconds) => store_field(scan::number(seconds, 2, 2), |second| parsed.set_second(second))?,
    None => after_minute,
  };
  let zone = scan::space(after_time)?;
  let mut remaining = store_field(scan::timezone_offset_2822(zone), |offset| parsed.set_offset(i64::from(offset)))?;
  while let Ok(after_comment) = scan::comment_2822(remaining) {
    remaining = after_comment;
  }
  Ok(remaining)
}

/// Tries to parse given string into `parsed` with given formatting items.
///
/// Returns `Ok` when the entire string has been parsed (otherwise `parsed` should not be used).
/// There should be no trailing string after parsing;
/// use a stray [`Item::Space`](./enum.Item.html#variant.Space) to trim whitespaces.
///
/// This particular date and time parser is:
///
/// - Greedy. It will consume the longest possible prefix. For example, `April` is always consumed
///   entirely when the long month name is requested; it equally accepts `Apr`, but prefers the
///   longer prefix in this case.
///
/// - Padding-agnostic (for numeric items). The [`Pad`](./enum.Pad.html) field is completely
///   ignored, so one can prepend any number of whitespace then any number of zeroes before numbers.
///
/// - (Still) obeying the intrinsic parsing width. This allows, for example, parsing `HHMMSS`.
///
/// # Errors
///
/// Returns a parse error for an invalid item, a mismatched or inconsistent field, or unconsumed
/// input.
pub fn parse<'a, I, B>(parsed: &mut Parsed, input: &str, items: I) -> ParseResult<()>
where
  I: Iterator<Item = B>,
  B: Borrow<Item<'a>>,
{
  match parse_internal(parsed, input, items) {
    Ok("") => Ok(()),
    Ok(_) => Err(TOO_LONG), // if there are trailing chars it is an error
    Err(failure) => Err(failure),
  }
}

/// Tries to parse given string into `parsed` with given formatting items.
/// Returns `Ok` with a slice of the unparsed remainder.
///
/// This particular date and time parser is:
///
/// - Greedy. It will consume the longest possible prefix. For example, `April` is always consumed
///   entirely when the long month name is requested; it equally accepts `Apr`, but prefers the
///   longer prefix in this case.
///
/// - Padding-agnostic (for numeric items). The [`Pad`](./enum.Pad.html) field is completely
///   ignored, so one can prepend any number of zeroes before numbers.
///
/// - (Still) obeying the intrinsic parsing width. This allows, for example, parsing `HHMMSS`.
///
/// # Errors
///
/// Returns a parse error for an invalid item or a field that fails to match the expected form or a
/// previously parsed value.
pub fn parse_and_remainder<'a, 'b, I, B>(parsed: &mut Parsed, input: &'b str, items: I) -> ParseResult<&'b str>
where
  I: Iterator<Item = B>,
  B: Borrow<Item<'a>>,
{
  parse_internal(parsed, input, items)
}

/// Consume format directives in order and return the unparsed input.
fn parse_internal<'item, 'input, Items, Field>(parsed: &mut Parsed, input: &'input str, mut items: Items) -> ParseResult<&'input str>
where
  Items: Iterator<Item = Field>,
  Field: Borrow<Item<'item>>,
{
  items.try_fold(input, |remaining, directive| match *directive.borrow() {
    Item::Literal(prefix) => literal_prefix(remaining, prefix),
    #[cfg(feature = "alloc")]
    Item::OwnedLiteral(ref prefix) => literal_prefix(remaining, prefix),
    Item::Space(_) => Ok(remaining.trim_start()),
    #[cfg(feature = "alloc")]
    Item::OwnedSpace(_) => Ok(remaining.trim_start()),
    Item::Numeric(ref number, _) => numeric_field(parsed, remaining.trim_start(), number),
    Item::Fixed(ref field) => fixed_field(parsed, remaining, field),
    Item::Error => Err(BAD_FORMAT),
  })
}

/// Consume one literal with a distinct error for a truncated input.
#[allow(
  clippy::single_call_fn,
  reason = "shares the truncated-versus-mismatched literal errors across borrowed and allocator-backed owned items"
)]
fn literal_prefix<'input>(input: &'input str, prefix: &str) -> ParseResult<&'input str> {
  input
    .strip_prefix(prefix)
    .ok_or(if input.len() < prefix.len() { TOO_SHORT } else { INVALID })
}

/// Store a scanned field, returning its unconsumed suffix only when the accumulator accepts the
/// value.
fn store_field<Value>(scanned: ParseResult<(&str, Value)>, setter: impl FnOnce(Value) -> ParseResult<()>) -> ParseResult<&str> {
  let (remaining, field) = scanned?;
  setter(field)?;
  Ok(remaining)
}

/// Read a numerical directive. A signed year with an explicit sign may exceed four digits.
#[allow(
  clippy::single_call_fn,
  reason = "keeps intrinsic widths and signed-year parsing together before committing a numeric field"
)]
fn numeric_field<'input>(parsed: &mut Parsed, input: &'input str, number: &Numeric) -> ParseResult<&'input str> {
  let (width, signed, set): (usize, bool, super::parsed::NumericSetter) = match *number {
    Numeric::Year => (4, true, Parsed::set_year),
    Numeric::YearDiv100 => (2, false, Parsed::set_year_div_100),
    Numeric::YearMod100 => (2, false, Parsed::set_year_mod_100),
    Numeric::IsoYear => (4, true, Parsed::set_isoyear),
    Numeric::IsoYearDiv100 => (2, false, Parsed::set_isoyear_div_100),
    Numeric::IsoYearMod100 => (2, false, Parsed::set_isoyear_mod_100),
    Numeric::Quarter => (1, false, Parsed::set_quarter),
    Numeric::Month => (2, false, Parsed::set_month),
    Numeric::Day => (2, false, Parsed::set_day),
    Numeric::WeekFromSun => (2, false, Parsed::set_week_from_sun),
    Numeric::WeekFromMon => (2, false, Parsed::set_week_from_mon),
    Numeric::IsoWeek => (2, false, Parsed::set_isoweek),
    Numeric::NumDaysFromSun => (1, false, set_weekday_with_num_days_from_sunday),
    Numeric::WeekdayFromMon => (1, false, set_weekday_with_number_from_monday),
    Numeric::Ordinal => (3, false, Parsed::set_ordinal),
    Numeric::Hour => (2, false, Parsed::set_hour),
    Numeric::Hour12 => (2, false, Parsed::set_hour12),
    Numeric::Minute => (2, false, Parsed::set_minute),
    Numeric::Second => (2, false, Parsed::set_second),
    Numeric::Nanosecond => (9, false, Parsed::set_nanosecond),
    Numeric::Timestamp => (usize::MAX, false, Parsed::set_timestamp),
    Numeric::Internal(ref internal) => match internal.reserved {},
  };
  // An explicit sign marks an extended year and allows digits beyond the usual field width.
  // Keep the default width for unsigned fields so adjacent numeric directives stay separable.
  let (digits, limit, negative) = match (signed, input.as_bytes().first()) {
    (true, Some(&b'-')) => (scan::char(input, '-')?, usize::MAX, true),
    (true, Some(&b'+')) => (scan::char(input, '+')?, usize::MAX, false),
    _ => (input, width, false),
  };
  store_field(scan::number(digits, 1, limit), |magnitude| {
    let signed_number = if negative {
      magnitude.checked_neg().ok_or(OUT_OF_RANGE)?
    } else {
      magnitude
    };
    set(parsed, signed_number)
  })
}

/// Read an optional decimal point followed by a fixed or variable number of fractional digits.
fn dotted_fraction<'input>(parsed: &mut Parsed, input: &'input str, width: Option<usize>) -> ParseResult<&'input str> {
  let Some(digits) = input.strip_prefix('.') else { return Ok(input) };
  let nanos = width.map_or_else(
    || scan::nanosecond(digits).map(|(rest, fraction)| (rest, i64::from(fraction))),
    |exact| scan::nanosecond_fixed(digits, exact),
  );
  store_field(nanos, |fraction| parsed.set_nanosecond(fraction))
}

/// Read a fixed field using its calendar, fractional-second, timezone, or RFC grammar.
#[allow(
  clippy::single_call_fn,
  reason = "isolates the named, fractional, offset and RFC grammars from the stateful format-item loop"
)]
fn fixed_field<'input>(parsed: &mut Parsed, input: &'input str, field: &Fixed) -> ParseResult<&'input str> {
  let month = |entry: crate::Month| i64::from(entry.number_from_month());
  match *field {
    Fixed::ShortMonthName => store_field(scan::short_month(input), |entry| parsed.set_month(month(entry))),
    Fixed::LongMonthName => store_field(scan::short_or_long_month(input), |entry| parsed.set_month(month(entry))),
    Fixed::ShortWeekdayName => store_field(scan::short_weekday(input), |weekday| parsed.set_weekday(weekday)),
    Fixed::LongWeekdayName => store_field(scan::short_or_long_weekday(input), |weekday| parsed.set_weekday(weekday)),
    Fixed::LowerAmPm | Fixed::UpperAmPm => {
      let prefix = input.as_bytes().first_chunk::<2>().ok_or(TOO_SHORT)?;
      let afternoon = match &prefix.map(|letter| letter.to_ascii_lowercase()) {
        b"am" => false,
        b"pm" => true,
        _ => return Err(INVALID),
      };
      parsed.set_ampm(afternoon)?;
      input.get(2..).ok_or(INVALID)
    }
    Fixed::Nanosecond => dotted_fraction(parsed, input, None),
    Fixed::Nanosecond3 => dotted_fraction(parsed, input, Some(3)),
    Fixed::Nanosecond6 => dotted_fraction(parsed, input, Some(6)),
    Fixed::Nanosecond9 => dotted_fraction(parsed, input, Some(9)),
    Fixed::TimezoneName => Ok(input.trim_start_matches(|letter: char| !letter.is_whitespace())),
    Fixed::TimezoneOffset | Fixed::TimezoneOffsetColon | Fixed::TimezoneOffsetDoubleColon | Fixed::TimezoneOffsetTripleColon => {
      store_field(scan::OffsetSyntax::Numeric.scan(input.trim_start()), |seconds| {
        parsed.set_offset(i64::from(seconds))
      })
    }
    Fixed::TimezoneOffsetZ | Fixed::TimezoneOffsetColonZ => store_field(scan::OffsetSyntax::WithZulu.scan(input.trim_start()), |seconds| {
      parsed.set_offset(i64::from(seconds))
    }),
    Fixed::Internal(ref internal) => {
      let precision = match internal.kind {
        InternalInternal::TimezoneOffsetPermissive => {
          return store_field(scan::OffsetSyntax::OptionalMinutes.scan(input.trim_start()), |seconds| {
            parsed.set_offset(i64::from(seconds))
          });
        }
        InternalInternal::Nanosecond3NoDot => 3,
        InternalInternal::Nanosecond6NoDot => 6,
        InternalInternal::Nanosecond9NoDot => 9,
      };
      store_field(scan::nanosecond_fixed(input, precision), |nanoseconds| {
        parsed.set_nanosecond(nanoseconds)
      })
    }
    Fixed::RFC2822 => parse_rfc2822(parsed, input),
    // The `%+` directive accepts UTC as well as Z and numeric offsets, so use the relaxed
    // grammar here. The dedicated RFC 3339 constructor checks the full wire input separately.
    Fixed::RFC3339 => parse_rfc3339_relaxed(parsed, input),
  }
}

/// Accepts a relaxed form of RFC3339.
/// A space or a 'T' are accepted as the separator between the date and time
/// parts. Additional spaces are allowed between each component.
///
/// All of these examples are equivalent:
/// ```
/// # use chrono::{DateTime, offset::FixedOffset};
/// "2012-12-12T12:12:12Z".parse::<DateTime<FixedOffset>>()?;
/// "2012-12-12 12:12:12Z".parse::<DateTime<FixedOffset>>()?;
/// "2012-  12-12T12:  12:12Z".parse::<DateTime<FixedOffset>>()?;
/// # Ok::<(), chrono::ParseError>(())
/// ```
impl str::FromStr for DateTime<FixedOffset> {
  type Err = ParseError;

  fn from_str(input: &str) -> ParseResult<Self> {
    let mut parsed = Parsed::new();
    let remaining = parse_rfc3339_relaxed(&mut parsed, input)?;
    if !remaining.trim_start().is_empty() {
      return Err(TOO_LONG);
    }
    parsed.resolve_datetime()
  }
}

/// Accepts a relaxed form of RFC3339.
///
/// Differences with RFC3339:
/// - Values don't require padding to two digits.
/// - Years outside the range 0...=9999 are accepted, but they must include a sign.
/// - `UTC` is accepted as a valid timezone name/offset (for compatibility with the debug format of
///   `DateTime<Utc>`.
/// - There can be spaces between any of the components.
/// - The colon in the offset may be missing.
fn parse_rfc3339_relaxed<'input>(parsed: &mut Parsed, input: &'input str) -> ParseResult<&'input str> {
  let after_date = parse_internal(parsed, input, ISO_DATE_FIELDS.iter())?;
  let time = after_date
    .strip_prefix(['t', 'T', ' '])
    .ok_or(if after_date.is_empty() { TOO_SHORT } else { INVALID })?;
  let zone = parse_internal(parsed, time, ISO_TIME_FIELDS.iter())?.trim_start();
  let scanned = if let Some((prefix, remaining)) = zone.split_at_checked(3)
    && prefix.eq_ignore_ascii_case("UTC")
  {
    Ok((remaining, 0))
  } else {
    scan::OffsetSyntax::WithZulu.scan(zone)
  };
  store_field(scanned, |offset| parsed.set_offset(i64::from(offset)))
}

#[cfg(test)]
mod tests {
  use core::iter::once;

  use crate::DateTime;
  use crate::FixedOffset;
  use crate::NaiveDateTime;
  use crate::Timelike as _;
  use crate::format::*;

  /// Construct the exact field accumulator expected after a successful parse.
  macro_rules! parsed {
    () => { Ok(Parsed::new()) };
    ($($field:ident: $value:expr),+ $(,)?) => {
      Ok(Parsed { $($field: Some($value),)+ ..Parsed::new() })
    };
  }

  /// Whitespace and literal tokens, including mismatches and trailing input.
  static LITERALS: &[ParseCase] = {
    use crate::format::Item::Literal;
    use crate::format::Item::Space;
    &[
      // empty string
      ("", &[], parsed!()),
      (" ", &[], Err(TOO_LONG)),
      ("a", &[], Err(TOO_LONG)),
      ("abc", &[], Err(TOO_LONG)),
      ("\u{1f920}", &[], Err(TOO_LONG)),
      // whitespaces
      ("", &[Space("")], parsed!()),
      (" ", &[Space(" ")], parsed!()),
      ("  ", &[Space("  ")], parsed!()),
      ("   ", &[Space("   ")], parsed!()),
      (" ", &[Space("")], parsed!()),
      ("  ", &[Space(" ")], parsed!()),
      ("   ", &[Space("  ")], parsed!()),
      ("    ", &[Space("  ")], parsed!()),
      ("", &[Space(" ")], parsed!()),
      (" ", &[Space("  ")], parsed!()),
      ("  ", &[Space("   ")], parsed!()),
      ("  ", &[Space("  "), Space("  ")], parsed!()),
      ("   ", &[Space("  "), Space("  ")], parsed!()),
      ("  ", &[Space(" "), Space(" ")], parsed!()),
      ("   ", &[Space("  "), Space(" ")], parsed!()),
      ("   ", &[Space(" "), Space("  ")], parsed!()),
      ("   ", &[Space(" "), Space(" "), Space(" ")], parsed!()),
      ("\t", &[Space("")], parsed!()),
      (" \n\r  \n", &[Space("")], parsed!()),
      ("\t", &[Space("\t")], parsed!()),
      ("\t", &[Space(" ")], parsed!()),
      (" ", &[Space("\t")], parsed!()),
      ("\t\r", &[Space("\t\r")], parsed!()),
      ("\t\r ", &[Space("\t\r ")], parsed!()),
      ("\t \r", &[Space("\t \r")], parsed!()),
      (" \t\r", &[Space(" \t\r")], parsed!()),
      (" \n\r  \n", &[Space(" \n\r  \n")], parsed!()),
      (" \t\n", &[Space(" \t")], parsed!()),
      (" \n\t", &[Space(" \t\n")], parsed!()),
      ("\u{2002}", &[Space("\u{2002}")], parsed!()),
      // most unicode whitespace characters
      (
        "\u{00A0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{3000}",
        &[Space(
          "\u{00A0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{3000}",
        )],
        parsed!(),
      ),
      // most unicode whitespace characters
      (
        "\u{00A0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{3000}",
        &[
          Space("\u{00A0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}"),
          Space("\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{3000}"),
        ],
        parsed!(),
      ),
      ("a", &[Space("")], Err(TOO_LONG)),
      ("a", &[Space(" ")], Err(TOO_LONG)),
      // a Space containing a literal does not match a literal
      ("a", &[Space("a")], Err(TOO_LONG)),
      ("abc", &[Space("")], Err(TOO_LONG)),
      ("abc", &[Space(" ")], Err(TOO_LONG)),
      (" abc", &[Space("")], Err(TOO_LONG)),
      (" abc", &[Space(" ")], Err(TOO_LONG)),
      // `\u{0363}` is combining diacritic mark "COMBINING LATIN SMALL LETTER A"

      // literal
      ("", &[Literal("")], parsed!()),
      ("", &[Literal("a")], Err(TOO_SHORT)),
      (" ", &[Literal("a")], Err(INVALID)),
      ("a", &[Literal("a")], parsed!()),
      ("+", &[Literal("+")], parsed!()),
      ("-", &[Literal("-")], parsed!()),
      ("\u{2212}", &[Literal("\u{2212}")], parsed!()), // MINUS SIGN (U+2212)
      (" ", &[Literal(" ")], parsed!()),               // a Literal may contain whitespace and match whitespace
      ("aa", &[Literal("a")], Err(TOO_LONG)),
      ("\u{1f920}", &[Literal("a")], Err(INVALID)),
      ("A", &[Literal("a")], Err(INVALID)),
      ("a", &[Literal("z")], Err(INVALID)),
      ("a", &[Literal("\u{1f920}")], Err(TOO_SHORT)),
      ("a", &[Literal("\u{0363}a")], Err(TOO_SHORT)),
      ("\u{0363}a", &[Literal("a")], Err(INVALID)),
      ("\u{0363}a", &[Literal("\u{0363}a")], parsed!()),
      ("a", &[Literal("ab")], Err(TOO_SHORT)),
      ("xy", &[Literal("xy")], parsed!()),
      ("xy", &[Literal("x"), Literal("y")], parsed!()),
      ("1", &[Literal("1")], parsed!()),
      ("1234", &[Literal("1234")], parsed!()),
      ("+1234", &[Literal("+1234")], parsed!()),
      ("-1234", &[Literal("-1234")], parsed!()),
      ("\u{2212}1234", &[Literal("\u{2212}1234")], parsed!()), // MINUS SIGN (U+2212)
      ("PST", &[Literal("PST")], parsed!()),
      ("\u{1f920}", &[Literal("\u{1f920}")], parsed!()),
      ("\u{1f920}a", &[Literal("\u{1f920}"), Literal("a")], parsed!()),
      ("\u{1f920}a\u{1f920}", &[Literal("\u{1f920}"), Literal("a\u{1f920}")], parsed!()),
      ("a\u{1f920}b", &[Literal("a"), Literal("\u{1f920}"), Literal("b")], parsed!()),
      // literals can be together
      ("xy", &[Literal("xy")], parsed!()),
      ("xyz", &[Literal("xyz")], parsed!()),
      // or literals can be apart
      ("xy", &[Literal("x"), Literal("y")], parsed!()),
      ("xyz", &[Literal("x"), Literal("yz")], parsed!()),
      ("xyz", &[Literal("xy"), Literal("z")], parsed!()),
      ("xyz", &[Literal("x"), Literal("y"), Literal("z")], parsed!()),
      //
      ("x y", &[Literal("x"), Literal("y")], Err(INVALID)),
      ("xy", &[Literal("x"), Space(""), Literal("y")], parsed!()),
      ("x y", &[Literal("x"), Space(""), Literal("y")], parsed!()),
      ("x y", &[Literal("x"), Space(" "), Literal("y")], parsed!()),
      // whitespaces + literals
      ("a\n", &[Literal("a"), Space("\n")], parsed!()),
      ("\tab\n", &[Space("\t"), Literal("ab"), Space("\n")], parsed!()),
      (
        "ab\tcd\ne",
        &[Literal("ab"), Space("\t"), Literal("cd"), Space("\n"), Literal("e")],
        parsed!(),
      ),
      (
        "+1ab\tcd\r\n+,.",
        &[Literal("+1ab"), Space("\t"), Literal("cd"), Space("\r\n"), Literal("+,.")],
        parsed!(),
      ),
      // whitespace and literals can be intermixed
      ("a\tb", &[Literal("a\tb")], parsed!()),
      ("a\tb", &[Literal("a"), Space("\t"), Literal("b")], parsed!()),
    ]
  };

  #[test]
  fn test_parse_whitespace_and_literal() -> Result<(), ParseFailures> {
    let rejected = LITERALS.iter().filter(|case| case.2.is_err());
    let accepted = LITERALS.iter().filter(|case| case.2.is_ok());
    verify_cases(rejected.chain(accepted)).map(drop)
  }

  /// Calendar numbers with signed years, intrinsic widths and padding.
  static NUMERIC_FIELDS: &[ParseCase] = {
    use crate::format::Item::Literal;
    use crate::format::Item::Space;
    use crate::format::Numeric::*;
    &[
      // numeric
      ("1987", &[num(Year)], parsed!(year: 1987)),
      ("1987 ", &[num(Year)], Err(TOO_LONG)),
      ("0x12", &[num(Year)], Err(TOO_LONG)), // `0` is parsed
      ("x123", &[num(Year)], Err(INVALID)),
      ("o123", &[num(Year)], Err(INVALID)),
      ("2015", &[num(Year)], parsed!(year: 2015)),
      ("0000", &[num(Year)], parsed!(year: 0)),
      ("9999", &[num(Year)], parsed!(year: 9999)),
      (" \t987", &[num(Year)], parsed!(year: 987)),
      (" \t987", &[Space(" \t"), num(Year)], parsed!(year: 987)),
      (
        " \t987\u{1f920}",
        &[Space(" \t"), num(Year), Literal("\u{1f920}")],
        parsed!(year: 987),
      ),
      ("987\u{1f920}", &[num(Year), Literal("\u{1f920}")], parsed!(year: 987)),
      ("5", &[num(Year)], parsed!(year: 5)),
      ("5\0", &[num(Year)], Err(TOO_LONG)),
      ("\x005", &[num(Year)], Err(INVALID)),
      ("", &[num(Year)], Err(TOO_SHORT)),
      ("12345", &[num(Year), Literal("5")], parsed!(year: 1234)),
      ("12345", &[nums(Year), Literal("5")], parsed!(year: 1234)),
      ("12345", &[num0(Year), Literal("5")], parsed!(year: 1234)),
      ("12341234", &[num(Year), num(Year)], parsed!(year: 1234)),
      ("1234 1234", &[num(Year), num(Year)], parsed!(year: 1234)),
      ("1234 1234", &[num(Year), Space(" "), num(Year)], parsed!(year: 1234)),
      ("1234 1235", &[num(Year), num(Year)], Err(IMPOSSIBLE)),
      ("1234 1234", &[num(Year), Literal("x"), num(Year)], Err(INVALID)),
      ("1234x1234", &[num(Year), Literal("x"), num(Year)], parsed!(year: 1234)),
      ("1234 x 1234", &[num(Year), Literal("x"), num(Year)], Err(INVALID)),
      ("1234xx1234", &[num(Year), Literal("x"), num(Year)], Err(INVALID)),
      ("1234xx1234", &[num(Year), Literal("xx"), num(Year)], parsed!(year: 1234)),
      (
        "1234 x 1234",
        &[num(Year), Space(" "), Literal("x"), Space(" "), num(Year)],
        parsed!(year: 1234),
      ),
      (
        "1234 x 1235",
        &[num(Year), Space(" "), Literal("x"), Space(" "), Literal("1235")],
        parsed!(year: 1234),
      ),
      // signed numeric
      ("-42", &[num(Year)], parsed!(year: -42)),
      ("+42", &[num(Year)], parsed!(year: 42)),
      ("-0042", &[num(Year)], parsed!(year: -42)),
      ("+0042", &[num(Year)], parsed!(year: 42)),
      ("-42195", &[num(Year)], parsed!(year: -42195)),
      ("\u{2212}42195", &[num(Year)], Err(INVALID)), // MINUS SIGN (U+2212)
      ("+42195", &[num(Year)], parsed!(year: 42195)),
      ("  -42195", &[num(Year)], parsed!(year: -42195)),
      (" +42195", &[num(Year)], parsed!(year: 42195)),
      ("  -42195", &[num(Year)], parsed!(year: -42195)),
      ("  +42195", &[num(Year)], parsed!(year: 42195)),
      ("-42195 ", &[num(Year)], Err(TOO_LONG)),
      ("+42195 ", &[num(Year)], Err(TOO_LONG)),
      ("  -   42", &[num(Year)], Err(INVALID)),
      ("  +   42", &[num(Year)], Err(INVALID)),
      ("  -42195", &[Space("  "), num(Year)], parsed!(year: -42195)),
      ("  \u{2212}42195", &[Space("  "), num(Year)], Err(INVALID)), // MINUS SIGN (U+2212)
      ("  +42195", &[Space("  "), num(Year)], parsed!(year: 42195)),
      ("  -   42", &[Space("  "), num(Year)], Err(INVALID)),
      ("  +   42", &[Space("  "), num(Year)], Err(INVALID)),
      ("-", &[num(Year)], Err(TOO_SHORT)),
      ("+", &[num(Year)], Err(TOO_SHORT)),
      // unsigned numeric
      ("345", &[num(Ordinal)], parsed!(ordinal: 345)),
      ("+345", &[num(Ordinal)], Err(INVALID)),
      ("-345", &[num(Ordinal)], Err(INVALID)),
      (" 345", &[num(Ordinal)], parsed!(ordinal: 345)),
      ("\u{2212}345", &[num(Ordinal)], Err(INVALID)), // MINUS SIGN (U+2212)
      ("345 ", &[num(Ordinal)], Err(TOO_LONG)),
      (" 345", &[Space(" "), num(Ordinal)], parsed!(ordinal: 345)),
      ("345 ", &[num(Ordinal), Space(" ")], parsed!(ordinal: 345)),
      (
        "345\u{1f920} ",
        &[num(Ordinal), Literal("\u{1f920}"), Space(" ")],
        parsed!(ordinal: 345),
      ),
      ("345\u{1f920}", &[num(Ordinal)], Err(TOO_LONG)),
      ("\u{0363}345", &[num(Ordinal)], Err(INVALID)),
      (" +345", &[num(Ordinal)], Err(INVALID)),
      (" -345", &[num(Ordinal)], Err(INVALID)),
      ("\t345", &[Space("\t"), num(Ordinal)], parsed!(ordinal: 345)),
      (" +345", &[Space(" "), num(Ordinal)], Err(INVALID)),
      (" -345", &[Space(" "), num(Ordinal)], Err(INVALID)),
      // various numeric fields
      ("1234 5678", &[num(Year), num(IsoYear)], parsed!(year: 1234, isoyear: 5678)),
      ("1234 5678", &[num(Year), num(IsoYear)], parsed!(year: 1234, isoyear: 5678)),
      (
        "12 34 56 78",
        &[num(YearDiv100), num(YearMod100), num(IsoYearDiv100), num(IsoYearMod100)],
        parsed!(year_div_100: 12, year_mod_100: 34, isoyear_div_100: 56, isoyear_mod_100: 78),
      ),
      (
        "1 1 2 3 4 5",
        &[
          num(Quarter),
          num(Month),
          num(Day),
          num(WeekFromSun),
          num(NumDaysFromSun),
          num(IsoWeek),
        ],
        parsed!(quarter: 1, month: 1, day: 2, week_from_sun: 3, weekday: Weekday::Thu, isoweek: 5),
      ),
      (
        "6 7 89 01",
        &[num(WeekFromMon), num(WeekdayFromMon), num(Ordinal), num(Hour12)],
        parsed!(week_from_mon: 6, weekday: Weekday::Sun, ordinal: 89, hour_mod_12: 1),
      ),
      (
        "23 45 6 78901234 567890123",
        &[num(Hour), num(Minute), num(Second), num(Nanosecond), num(Timestamp)],
        parsed!(hour_div_12: 1, hour_mod_12: 11, minute: 45, second: 6, nanosecond: 78_901_234, timestamp: 567_890_123),
      ),
    ]
  };

  #[test]
  fn test_parse_numeric() -> Result<(), ParseFailures> {
    verify_cases(NUMERIC_FIELDS).map(drop)
  }

  /// Calendar names and meridiems with valid and invalid spellings.
  static FIXED_FIELDS: &[ParseCase] = {
    use crate::format::Fixed::*;
    use crate::format::Item::Literal;
    use crate::format::Item::Space;
    &[
      // fixed: month and weekday names
      ("apr", &[fixed(ShortMonthName)], parsed!(month: 4)),
      ("Apr", &[fixed(ShortMonthName)], parsed!(month: 4)),
      ("APR", &[fixed(ShortMonthName)], parsed!(month: 4)),
      ("ApR", &[fixed(ShortMonthName)], parsed!(month: 4)),
      ("\u{0363}APR", &[fixed(ShortMonthName)], Err(INVALID)),
      ("April", &[fixed(ShortMonthName)], Err(TOO_LONG)), // `Apr` is parsed
      ("A", &[fixed(ShortMonthName)], Err(TOO_SHORT)),
      ("Sol", &[fixed(ShortMonthName)], Err(INVALID)),
      ("Apr", &[fixed(LongMonthName)], parsed!(month: 4)),
      ("Apri", &[fixed(LongMonthName)], Err(TOO_LONG)), // `Apr` is parsed
      ("April", &[fixed(LongMonthName)], parsed!(month: 4)),
      ("Aprill", &[fixed(LongMonthName)], Err(TOO_LONG)),
      ("Aprill", &[fixed(LongMonthName), Literal("l")], parsed!(month: 4)),
      ("Aprl", &[fixed(LongMonthName), Literal("l")], parsed!(month: 4)),
      ("April", &[fixed(LongMonthName), Literal("il")], Err(TOO_SHORT)), // do not backtrack
      ("thu", &[fixed(ShortWeekdayName)], parsed!(weekday: Weekday::Thu)),
      ("Thu", &[fixed(ShortWeekdayName)], parsed!(weekday: Weekday::Thu)),
      ("THU", &[fixed(ShortWeekdayName)], parsed!(weekday: Weekday::Thu)),
      ("tHu", &[fixed(ShortWeekdayName)], parsed!(weekday: Weekday::Thu)),
      ("Thursday", &[fixed(ShortWeekdayName)], Err(TOO_LONG)), // `Thu` is parsed
      ("T", &[fixed(ShortWeekdayName)], Err(TOO_SHORT)),
      ("The", &[fixed(ShortWeekdayName)], Err(INVALID)),
      ("Nop", &[fixed(ShortWeekdayName)], Err(INVALID)),
      ("Thu", &[fixed(LongWeekdayName)], parsed!(weekday: Weekday::Thu)),
      ("Thur", &[fixed(LongWeekdayName)], Err(TOO_LONG)),  // `Thu` is parsed
      ("Thurs", &[fixed(LongWeekdayName)], Err(TOO_LONG)), // `Thu` is parsed
      ("Thursday", &[fixed(LongWeekdayName)], parsed!(weekday: Weekday::Thu)),
      ("Thursdays", &[fixed(LongWeekdayName)], Err(TOO_LONG)),
      ("Thursdays", &[fixed(LongWeekdayName), Literal("s")], parsed!(weekday: Weekday::Thu)),
      ("Thus", &[fixed(LongWeekdayName), Literal("s")], parsed!(weekday: Weekday::Thu)),
      ("Thursday", &[fixed(LongWeekdayName), Literal("rsday")], Err(TOO_SHORT)), // do not backtrack
      // fixed: am/pm
      ("am", &[fixed(LowerAmPm)], parsed!(hour_div_12: 0)),
      ("pm", &[fixed(LowerAmPm)], parsed!(hour_div_12: 1)),
      ("AM", &[fixed(LowerAmPm)], parsed!(hour_div_12: 0)),
      ("PM", &[fixed(LowerAmPm)], parsed!(hour_div_12: 1)),
      ("am", &[fixed(UpperAmPm)], parsed!(hour_div_12: 0)),
      ("pm", &[fixed(UpperAmPm)], parsed!(hour_div_12: 1)),
      ("AM", &[fixed(UpperAmPm)], parsed!(hour_div_12: 0)),
      ("PM", &[fixed(UpperAmPm)], parsed!(hour_div_12: 1)),
      ("Am", &[fixed(LowerAmPm)], parsed!(hour_div_12: 0)),
      (" Am", &[Space(" "), fixed(LowerAmPm)], parsed!(hour_div_12: 0)),
      ("Am\u{1f920}", &[fixed(LowerAmPm), Literal("\u{1f920}")], parsed!(hour_div_12: 0)),
      ("\u{1f920}Am", &[Literal("\u{1f920}"), fixed(LowerAmPm)], parsed!(hour_div_12: 0)),
      ("\u{0363}am", &[fixed(LowerAmPm)], Err(INVALID)),
      ("\u{0360}am", &[fixed(LowerAmPm)], Err(INVALID)),
      (" Am", &[fixed(LowerAmPm)], Err(INVALID)),
      ("Am ", &[fixed(LowerAmPm)], Err(TOO_LONG)),
      ("a.m.", &[fixed(LowerAmPm)], Err(INVALID)),
      ("A.M.", &[fixed(LowerAmPm)], Err(INVALID)),
      ("ame", &[fixed(LowerAmPm)], Err(TOO_LONG)), // `am` is parsed
      ("a", &[fixed(LowerAmPm)], Err(TOO_SHORT)),
      ("p", &[fixed(LowerAmPm)], Err(TOO_SHORT)),
      ("x", &[fixed(LowerAmPm)], Err(TOO_SHORT)),
      ("xx", &[fixed(LowerAmPm)], Err(INVALID)),
      ("", &[fixed(LowerAmPm)], Err(TOO_SHORT)),
    ]
  };

  #[test]
  fn test_parse_fixed() -> Result<(), ParseFailures> {
    verify_cases(FIXED_FIELDS).map(drop)
  }

  /// Fractional seconds with and without a decimal point at each precision.
  static FRACTIONS: &[ParseCase] = {
    use crate::format::Fixed::Nanosecond;
    use crate::format::Fixed::Nanosecond3;
    use crate::format::Fixed::Nanosecond6;
    use crate::format::Fixed::Nanosecond9;
    use crate::format::InternalInternal::*;
    use crate::format::Item::Literal;
    use crate::format::Numeric::Second;
    &[
      // fixed: dot plus nanoseconds
      ("", &[fixed(Nanosecond)], parsed!()), // no field set, but not an error
      (".", &[fixed(Nanosecond)], Err(TOO_SHORT)),
      ("4", &[fixed(Nanosecond)], Err(TOO_LONG)), // never consumes `4`
      ("4", &[fixed(Nanosecond), num(Second)], parsed!(second: 4)),
      (".0", &[fixed(Nanosecond)], parsed!(nanosecond: 0)),
      (".4", &[fixed(Nanosecond)], parsed!(nanosecond: 400_000_000)),
      (".42", &[fixed(Nanosecond)], parsed!(nanosecond: 420_000_000)),
      (".421", &[fixed(Nanosecond)], parsed!(nanosecond: 421_000_000)),
      (".42195", &[fixed(Nanosecond)], parsed!(nanosecond: 421_950_000)),
      (".421951", &[fixed(Nanosecond)], parsed!(nanosecond: 421_951_000)),
      (".4219512", &[fixed(Nanosecond)], parsed!(nanosecond: 421_951_200)),
      (".42195123", &[fixed(Nanosecond)], parsed!(nanosecond: 421_951_230)),
      (".421950803", &[fixed(Nanosecond)], parsed!(nanosecond: 421_950_803)),
      (".4219508035", &[fixed(Nanosecond)], parsed!(nanosecond: 421_950_803)),
      (".42195080354", &[fixed(Nanosecond)], parsed!(nanosecond: 421_950_803)),
      (".421950803547", &[fixed(Nanosecond)], parsed!(nanosecond: 421_950_803)),
      (".000000003", &[fixed(Nanosecond)], parsed!(nanosecond: 3)),
      (".0000000031", &[fixed(Nanosecond)], parsed!(nanosecond: 3)),
      (".0000000035", &[fixed(Nanosecond)], parsed!(nanosecond: 3)),
      (".000000003547", &[fixed(Nanosecond)], parsed!(nanosecond: 3)),
      (".0000000009", &[fixed(Nanosecond)], parsed!(nanosecond: 0)),
      (".000000000547", &[fixed(Nanosecond)], parsed!(nanosecond: 0)),
      (".0000000009999999999999999999999999", &[fixed(Nanosecond)], parsed!(nanosecond: 0)),
      (
        ".4\u{1f920}",
        &[fixed(Nanosecond), Literal("\u{1f920}")],
        parsed!(nanosecond: 400_000_000),
      ),
      (".4x", &[fixed(Nanosecond)], Err(TOO_LONG)),
      (".  4", &[fixed(Nanosecond)], Err(INVALID)),
      ("  .4", &[fixed(Nanosecond)], Err(TOO_LONG)), // no automatic trimming
      // fixed-length fractions of a second
      ("", &[fixed(Nanosecond3)], parsed!()),      // no field set, but not an error
      ("4", &[fixed(Nanosecond3)], Err(TOO_LONG)), // never consumes `4`
      (".12", &[fixed(Nanosecond3)], Err(TOO_SHORT)),
      (".123", &[fixed(Nanosecond3)], parsed!(nanosecond: 123_000_000)),
      (".1234", &[fixed(Nanosecond3)], Err(TOO_LONG)),
      (".1234", &[fixed(Nanosecond3), Literal("4")], parsed!(nanosecond: 123_000_000)),
      ("", &[fixed(Nanosecond6)], parsed!()),      // no field set, but not an error
      ("4", &[fixed(Nanosecond6)], Err(TOO_LONG)), // never consumes `4`
      (".12345", &[fixed(Nanosecond6)], Err(TOO_SHORT)),
      (".123456", &[fixed(Nanosecond6)], parsed!(nanosecond: 123_456_000)),
      (".1234567", &[fixed(Nanosecond6)], Err(TOO_LONG)),
      (".1234567", &[fixed(Nanosecond6), Literal("7")], parsed!(nanosecond: 123_456_000)),
      ("", &[fixed(Nanosecond9)], parsed!()),      // no field set, but not an error
      ("4", &[fixed(Nanosecond9)], Err(TOO_LONG)), // never consumes `4`
      (".12345678", &[fixed(Nanosecond9)], Err(TOO_SHORT)),
      (".123456789", &[fixed(Nanosecond9)], parsed!(nanosecond: 123_456_789)),
      (".1234567890", &[fixed(Nanosecond9)], Err(TOO_LONG)),
      (".1234567890", &[fixed(Nanosecond9), Literal("0")], parsed!(nanosecond: 123_456_789)),
      // fixed: nanoseconds without the dot
      ("", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_SHORT)),
      (".", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_SHORT)),
      ("0", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_SHORT)),
      ("4", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_SHORT)),
      ("42", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_SHORT)),
      ("421", &[internal_fixed(Nanosecond3NoDot)], parsed!(nanosecond: 421_000_000)),
      ("4210", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_LONG)),
      (
        "42143",
        &[internal_fixed(Nanosecond3NoDot), num(Second)],
        parsed!(nanosecond: 421_000_000, second: 43),
      ),
      (
        "421\u{1f920}",
        &[internal_fixed(Nanosecond3NoDot), Literal("\u{1f920}")],
        parsed!(nanosecond: 421_000_000),
      ),
      (
        "\u{1f920}421",
        &[Literal("\u{1f920}"), internal_fixed(Nanosecond3NoDot)],
        parsed!(nanosecond: 421_000_000),
      ),
      ("42195", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_LONG)),
      ("123456789", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_LONG)),
      ("4x", &[internal_fixed(Nanosecond3NoDot)], Err(TOO_SHORT)),
      ("  4", &[internal_fixed(Nanosecond3NoDot)], Err(INVALID)),
      (".421", &[internal_fixed(Nanosecond3NoDot)], Err(INVALID)),
      ("", &[internal_fixed(Nanosecond6NoDot)], Err(TOO_SHORT)),
      (".", &[internal_fixed(Nanosecond6NoDot)], Err(TOO_SHORT)),
      ("0", &[internal_fixed(Nanosecond6NoDot)], Err(TOO_SHORT)),
      ("1234", &[internal_fixed(Nanosecond6NoDot)], Err(TOO_SHORT)),
      ("12345", &[internal_fixed(Nanosecond6NoDot)], Err(TOO_SHORT)),
      ("421950", &[internal_fixed(Nanosecond6NoDot)], parsed!(nanosecond: 421_950_000)),
      ("000003", &[internal_fixed(Nanosecond6NoDot)], parsed!(nanosecond: 3000)),
      ("000000", &[internal_fixed(Nanosecond6NoDot)], parsed!(nanosecond: 0)),
      ("1234567", &[internal_fixed(Nanosecond6NoDot)], Err(TOO_LONG)),
      ("123456789", &[internal_fixed(Nanosecond6NoDot)], Err(TOO_LONG)),
      ("4x", &[internal_fixed(Nanosecond6NoDot)], Err(TOO_SHORT)),
      ("     4", &[internal_fixed(Nanosecond6NoDot)], Err(INVALID)),
      (".42100", &[internal_fixed(Nanosecond6NoDot)], Err(INVALID)),
      ("", &[internal_fixed(Nanosecond9NoDot)], Err(TOO_SHORT)),
      (".", &[internal_fixed(Nanosecond9NoDot)], Err(TOO_SHORT)),
      ("42195", &[internal_fixed(Nanosecond9NoDot)], Err(TOO_SHORT)),
      ("12345678", &[internal_fixed(Nanosecond9NoDot)], Err(TOO_SHORT)),
      ("421950803", &[internal_fixed(Nanosecond9NoDot)], parsed!(nanosecond: 421_950_803)),
      ("000000003", &[internal_fixed(Nanosecond9NoDot)], parsed!(nanosecond: 3)),
      (
        "42195080354",
        &[internal_fixed(Nanosecond9NoDot), num(Second)],
        parsed!(nanosecond: 421_950_803, second: 54),
      ), // don't skip digits that come after the 9
      ("1234567890", &[internal_fixed(Nanosecond9NoDot)], Err(TOO_LONG)),
      ("000000000", &[internal_fixed(Nanosecond9NoDot)], parsed!(nanosecond: 0)),
      ("00000000x", &[internal_fixed(Nanosecond9NoDot)], Err(INVALID)),
      ("        4", &[internal_fixed(Nanosecond9NoDot)], Err(INVALID)),
      (".42100000", &[internal_fixed(Nanosecond9NoDot)], Err(INVALID)),
    ]
  };

  #[test]
  fn test_parse_fixed_nanosecond() -> Result<(), ParseFailures> {
    verify_cases(FRACTIONS).map(drop)
  }

  /// Timezone designations, separators, signs and permitted offset ranges.
  static TIMEZONE_FIELDS: &[ParseCase] = {
    use crate::format::Fixed::*;
    use crate::format::InternalInternal::*;
    use crate::format::Item::Literal;
    &[
      // TimezoneOffset
      ("1", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("12", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("123", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("1234", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("12345", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("123456", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("1234567", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("+1", &[fixed(TimezoneOffset)], Err(TOO_SHORT)),
      ("+12", &[fixed(TimezoneOffset)], Err(TOO_SHORT)),
      ("+123", &[fixed(TimezoneOffset)], Err(TOO_SHORT)),
      ("+1234", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("+12345", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+123456", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+1234567", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12345678", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12:", &[fixed(TimezoneOffset)], Err(TOO_SHORT)),
      ("+12:3", &[fixed(TimezoneOffset)], Err(TOO_SHORT)),
      ("+12:34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("-12:34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("\u{2212}12:34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)), // MINUS SIGN (U+2212)
      ("+12:34:", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12:34:5", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12:34:56", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12:34:56:", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12 34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("+12  34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("12:34", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("12:34:56", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("+12::34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("+12: :34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("+12:::34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("+12::::34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("+12::34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("+12:34:56", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12:3456", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+1234:56", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+1234:567", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+00:00", &[fixed(TimezoneOffset)], parsed!(offset: 0)),
      ("-00:00", &[fixed(TimezoneOffset)], parsed!(offset: 0)),
      ("\u{2212}00:00", &[fixed(TimezoneOffset)], parsed!(offset: 0)), // MINUS SIGN (U+2212)
      ("+00:01", &[fixed(TimezoneOffset)], parsed!(offset: 60)),
      ("-00:01", &[fixed(TimezoneOffset)], parsed!(offset: -60)),
      ("+00:30", &[fixed(TimezoneOffset)], parsed!(offset: 1_800)),
      ("-00:30", &[fixed(TimezoneOffset)], parsed!(offset: -1_800)),
      ("+24:00", &[fixed(TimezoneOffset)], parsed!(offset: 86_400)),
      ("-24:00", &[fixed(TimezoneOffset)], parsed!(offset: -86_400)),
      ("\u{2212}24:00", &[fixed(TimezoneOffset)], parsed!(offset: -86_400)), // MINUS SIGN (U+2212)
      ("+99:59", &[fixed(TimezoneOffset)], parsed!(offset: 359_940)),
      ("-99:59", &[fixed(TimezoneOffset)], parsed!(offset: -359_940)),
      ("+00:60", &[fixed(TimezoneOffset)], Err(OUT_OF_RANGE)),
      ("+00:99", &[fixed(TimezoneOffset)], Err(OUT_OF_RANGE)),
      ("#12:34", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("+12:34 ", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12 34 ", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      (" +12:34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      (" -12:34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      (" \u{2212}12:34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)), // MINUS SIGN (U+2212)
      ("  +12:34", &[fixed(TimezoneOffset)], parsed!(offset: 45_240)),
      ("  -12:34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("\t -12:34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("-12: 34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("-12 :34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("-12 : 34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("-12 :  34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("-12  : 34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("-12:  34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("-12  :34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("-12  :  34", &[fixed(TimezoneOffset)], parsed!(offset: -45_240)),
      ("12:34 ", &[fixed(TimezoneOffset)], Err(INVALID)),
      (" 12:34", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("", &[fixed(TimezoneOffset)], Err(TOO_SHORT)),
      ("+", &[fixed(TimezoneOffset)], Err(TOO_SHORT)),
      (
        "+12345",
        &[fixed(TimezoneOffset), num(Numeric::Day)],
        parsed!(offset: 45_240, day: 5),
      ),
      (
        "+12:345",
        &[fixed(TimezoneOffset), num(Numeric::Day)],
        parsed!(offset: 45_240, day: 5),
      ),
      ("+12:34:", &[fixed(TimezoneOffset), Literal(":")], parsed!(offset: 45_240)),
      ("Z12:34", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("X12:34", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("Z+12:34", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("X+12:34", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("X\u{2212}12:34", &[fixed(TimezoneOffset)], Err(INVALID)), // MINUS SIGN (U+2212)
      ("\u{1f920}+12:34", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("+12:34\u{1f920}", &[fixed(TimezoneOffset)], Err(TOO_LONG)),
      ("+12:\u{1f920}34", &[fixed(TimezoneOffset)], Err(INVALID)),
      (
        "+1234\u{1f920}",
        &[fixed(TimezoneOffset), Literal("\u{1f920}")],
        parsed!(offset: 45_240),
      ),
      (
        "-1234\u{1f920}",
        &[fixed(TimezoneOffset), Literal("\u{1f920}")],
        parsed!(offset: -45_240),
      ),
      (
        "\u{2212}1234\u{1f920}",
        &[fixed(TimezoneOffset), Literal("\u{1f920}")],
        parsed!(offset: -45_240),
      ), // MINUS SIGN (U+2212)
      (
        "+12:34\u{1f920}",
        &[fixed(TimezoneOffset), Literal("\u{1f920}")],
        parsed!(offset: 45_240),
      ),
      (
        "-12:34\u{1f920}",
        &[fixed(TimezoneOffset), Literal("\u{1f920}")],
        parsed!(offset: -45_240),
      ),
      (
        "\u{2212}12:34\u{1f920}",
        &[fixed(TimezoneOffset), Literal("\u{1f920}")],
        parsed!(offset: -45_240),
      ), // MINUS SIGN (U+2212)
      (
        "\u{1f920}+12:34",
        &[Literal("\u{1f920}"), fixed(TimezoneOffset)],
        parsed!(offset: 45_240),
      ),
      ("Z", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("A", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("PST", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("#Z", &[fixed(TimezoneOffset)], Err(INVALID)),
      (":Z", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("+Z", &[fixed(TimezoneOffset)], Err(TOO_SHORT)),
      ("+:Z", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("+Z:", &[fixed(TimezoneOffset)], Err(INVALID)),
      ("z", &[fixed(TimezoneOffset)], Err(INVALID)),
      (" :Z", &[fixed(TimezoneOffset)], Err(INVALID)),
      (" Z", &[fixed(TimezoneOffset)], Err(INVALID)),
      (" z", &[fixed(TimezoneOffset)], Err(INVALID)),
      // TimezoneOffsetColon
      ("1", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("123", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("1234", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12345", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("123456", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("1234567", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12345678", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("+1", &[fixed(TimezoneOffsetColon)], Err(TOO_SHORT)),
      ("+12", &[fixed(TimezoneOffsetColon)], Err(TOO_SHORT)),
      ("+123", &[fixed(TimezoneOffsetColon)], Err(TOO_SHORT)),
      ("+1234", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("-1234", &[fixed(TimezoneOffsetColon)], parsed!(offset: -45_240)),
      ("\u{2212}1234", &[fixed(TimezoneOffsetColon)], parsed!(offset: -45_240)), // MINUS SIGN (U+2212)
      ("+12345", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+123456", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+1234567", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+12345678", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("1:", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12:", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12:3", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12:34", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12:34:", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12:34:5", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("12:34:56", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("+1:", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("+12:", &[fixed(TimezoneOffsetColon)], Err(TOO_SHORT)),
      ("+12:3", &[fixed(TimezoneOffsetColon)], Err(TOO_SHORT)),
      ("+12:34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("-12:34", &[fixed(TimezoneOffsetColon)], parsed!(offset: -45_240)),
      ("\u{2212}12:34", &[fixed(TimezoneOffsetColon)], parsed!(offset: -45_240)), // MINUS SIGN (U+2212)
      ("+12:34:", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+12:34:5", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+12:34:56", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+12:34:56:", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+12:34:56:7", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+12:34:56:78", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+12:3456", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("+1234:56", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      ("\u{2212}12:34", &[fixed(TimezoneOffsetColon)], parsed!(offset: -45_240)), // MINUS SIGN (U+2212)
      ("\u{2212}12 : 34", &[fixed(TimezoneOffsetColon)], parsed!(offset: -45_240)), // MINUS SIGN (U+2212)
      ("+12 :34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12: 34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12 34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12: 34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12 :34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12 : 34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("-12 : 34", &[fixed(TimezoneOffsetColon)], parsed!(offset: -45_240)),
      ("+12  : 34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12 :  34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12  :  34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12::34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12: :34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12:::34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12::::34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("+12::34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("#1234", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("#12:34", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("+12:34 ", &[fixed(TimezoneOffsetColon)], Err(TOO_LONG)),
      (" +12:34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("\t+12:34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("\t\t+12:34", &[fixed(TimezoneOffsetColon)], parsed!(offset: 45_240)),
      ("12:34 ", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      (" 12:34", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("", &[fixed(TimezoneOffsetColon)], Err(TOO_SHORT)),
      ("+", &[fixed(TimezoneOffsetColon)], Err(TOO_SHORT)),
      (":", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      (
        "+12345",
        &[fixed(TimezoneOffsetColon), num(Numeric::Day)],
        parsed!(offset: 45_240, day: 5),
      ),
      (
        "+12:345",
        &[fixed(TimezoneOffsetColon), num(Numeric::Day)],
        parsed!(offset: 45_240, day: 5),
      ),
      ("+12:34:", &[fixed(TimezoneOffsetColon), Literal(":")], parsed!(offset: 45_240)),
      ("Z", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("A", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("PST", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("#Z", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      (":Z", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("+Z", &[fixed(TimezoneOffsetColon)], Err(TOO_SHORT)),
      ("+:Z", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("+Z:", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      ("z", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      (" :Z", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      (" Z", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      (" z", &[fixed(TimezoneOffsetColon)], Err(INVALID)),
      // testing `TimezoneOffsetColon` also tests same path as `TimezoneOffsetDoubleColon`
      // and `TimezoneOffsetTripleColon` for function `parse_internal`.
      // No need for separate tests for `TimezoneOffsetDoubleColon` and
      // `TimezoneOffsetTripleColon`.

      // TimezoneOffsetZ
      ("1", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("123", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("1234", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12345", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("123456", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("1234567", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12345678", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("+1", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("+12", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("+123", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("+1234", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("-1234", &[fixed(TimezoneOffsetZ)], parsed!(offset: -45_240)),
      ("\u{2212}1234", &[fixed(TimezoneOffsetZ)], parsed!(offset: -45_240)), // MINUS SIGN (U+2212)
      ("+12345", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+123456", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+1234567", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12345678", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("1:", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12:", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12:3", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12:34", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12:34:", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12:34:5", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("12:34:56", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("+1:", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("+12:", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("+12:3", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("+12:34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("-12:34", &[fixed(TimezoneOffsetZ)], parsed!(offset: -45_240)),
      ("\u{2212}12:34", &[fixed(TimezoneOffsetZ)], parsed!(offset: -45_240)), // MINUS SIGN (U+2212)
      ("+12:34:", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12:34:5", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12:34:56", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12:34:56:", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12:34:56:7", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12:34:56:78", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12::34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("+12:3456", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+1234:56", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12 34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("+12  34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("+12: 34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("+12 :34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("+12 : 34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("+12  : 34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("+12 :  34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("+12  :  34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      ("12:34 ", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      (" 12:34", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("+12:34 ", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("+12 34 ", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      (" +12:34", &[fixed(TimezoneOffsetZ)], parsed!(offset: 45_240)),
      (
        "+12345",
        &[fixed(TimezoneOffsetZ), num(Numeric::Day)],
        parsed!(offset: 45_240, day: 5),
      ),
      (
        "+12:345",
        &[fixed(TimezoneOffsetZ), num(Numeric::Day)],
        parsed!(offset: 45_240, day: 5),
      ),
      ("+12:34:", &[fixed(TimezoneOffsetZ), Literal(":")], parsed!(offset: 45_240)),
      ("Z12:34", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("X12:34", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("Z", &[fixed(TimezoneOffsetZ)], parsed!(offset: 0)),
      ("z", &[fixed(TimezoneOffsetZ)], parsed!(offset: 0)),
      (" Z", &[fixed(TimezoneOffsetZ)], parsed!(offset: 0)),
      (" z", &[fixed(TimezoneOffsetZ)], parsed!(offset: 0)),
      ("\u{0363}Z", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("Z ", &[fixed(TimezoneOffsetZ)], Err(TOO_LONG)),
      ("A", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("PST", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("#Z", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      (":Z", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      (":z", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("+Z", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("-Z", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("+A", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("+\u{1f643}", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("+Z:", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      (" :Z", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      (" +Z", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      (" -Z", &[fixed(TimezoneOffsetZ)], Err(TOO_SHORT)),
      ("+:Z", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("Y", &[fixed(TimezoneOffsetZ)], Err(INVALID)),
      ("Zulu", &[fixed(TimezoneOffsetZ), Literal("ulu")], parsed!(offset: 0)),
      ("zulu", &[fixed(TimezoneOffsetZ), Literal("ulu")], parsed!(offset: 0)),
      ("+1234ulu", &[fixed(TimezoneOffsetZ), Literal("ulu")], parsed!(offset: 45_240)),
      ("+12:34ulu", &[fixed(TimezoneOffsetZ), Literal("ulu")], parsed!(offset: 45_240)),
      // Testing `TimezoneOffsetZ` also tests same path as `TimezoneOffsetColonZ`
      // in function `parse_internal`.
      // No need for separate tests for `TimezoneOffsetColonZ`.

      // TimezoneOffsetPermissive
      ("1", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("123", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("1234", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12345", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("123456", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("1234567", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12345678", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("+1", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_SHORT)),
      ("+12", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 43_200)),
      ("+123", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_SHORT)),
      ("+1234", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("-1234", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: -45_240)),
      (
        "\u{2212}1234",
        &[internal_fixed(TimezoneOffsetPermissive)],
        parsed!(offset: -45_240),
      ), // MINUS SIGN (U+2212)
      ("+12345", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+123456", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+1234567", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+12345678", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("1:", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12:", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12:3", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12:34", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12:34:", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12:34:5", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("12:34:56", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("+1:", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("+12:", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 43_200)),
      ("+12:3", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_SHORT)),
      ("+12:34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("-12:34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: -45_240)),
      (
        "\u{2212}12:34",
        &[internal_fixed(TimezoneOffsetPermissive)],
        parsed!(offset: -45_240),
      ), // MINUS SIGN (U+2212)
      ("+12:34:", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+12:34:5", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+12:34:56", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+12:34:56:", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+12:34:56:7", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+12:34:56:78", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+12 34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12  34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12 :34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12: 34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12 : 34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12  :34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12:  34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12  :  34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12::34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12 ::34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12: :34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12:: 34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12  ::34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12:  :34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12::  34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12:::34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("+12::::34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      ("12:34 ", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      (" 12:34", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("+12:34 ", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      (" +12:34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 45_240)),
      (" -12:34", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: -45_240)),
      (
        " \u{2212}12:34",
        &[internal_fixed(TimezoneOffsetPermissive)],
        parsed!(offset: -45_240),
      ), // MINUS SIGN (U+2212)
      (
        "+12345",
        &[internal_fixed(TimezoneOffsetPermissive), num(Numeric::Day)],
        parsed!(offset: 45_240, day: 5),
      ),
      (
        "+12:345",
        &[internal_fixed(TimezoneOffsetPermissive), num(Numeric::Day)],
        parsed!(offset: 45_240, day: 5),
      ),
      (
        "+12:34:",
        &[internal_fixed(TimezoneOffsetPermissive), Literal(":")],
        parsed!(offset: 45_240),
      ),
      ("\u{1f920}+12:34", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("+12:34\u{1f920}", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("+12:\u{1f920}34", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      (
        "+12:34\u{1f920}",
        &[internal_fixed(TimezoneOffsetPermissive), Literal("\u{1f920}")],
        parsed!(offset: 45_240),
      ),
      (
        "\u{1f920}+12:34",
        &[Literal("\u{1f920}"), internal_fixed(TimezoneOffsetPermissive)],
        parsed!(offset: 45_240),
      ),
      ("Z", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 0)),
      ("A", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("PST", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("z", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 0)),
      (" Z", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 0)),
      (" z", &[internal_fixed(TimezoneOffsetPermissive)], parsed!(offset: 0)),
      ("Z ", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_LONG)),
      ("#Z", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      (":Z", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      (":z", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("+Z", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_SHORT)),
      ("-Z", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_SHORT)),
      ("+A", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_SHORT)),
      ("+PST", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("+\u{1f643}", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("+Z:", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      (" :Z", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      (" +Z", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_SHORT)),
      (" -Z", &[internal_fixed(TimezoneOffsetPermissive)], Err(TOO_SHORT)),
      ("+:Z", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      ("Y", &[internal_fixed(TimezoneOffsetPermissive)], Err(INVALID)),
      // TimezoneName
      ("CEST", &[fixed(TimezoneName)], parsed!()),
      ("cest", &[fixed(TimezoneName)], parsed!()),     // lowercase
      ("XXXXXXXX", &[fixed(TimezoneName)], parsed!()), // not a real timezone name
      ("!!!!", &[fixed(TimezoneName)], parsed!()),     // not a real timezone name!
      ("CEST 5", &[fixed(TimezoneName), Literal(" "), num(Numeric::Day)], parsed!(day: 5)),
      ("CEST ", &[fixed(TimezoneName)], Err(TOO_LONG)),
      (" CEST", &[fixed(TimezoneName)], Err(TOO_LONG)),
      ("CE ST", &[fixed(TimezoneName)], Err(TOO_LONG)),
    ]
  };

  #[test]
  fn test_parse_fixed_timezone_offset() -> Result<(), ParseFailures> {
    verify_cases(TIMEZONE_FIELDS).map(drop)
  }

  /// Unpadded RFC fields with a specific separator and offset grammar.
  const fn combined_fields(separator: Item<'static>, offset: Item<'static>) -> [Item<'static>; 12] {
    [
      num(Numeric::Year),
      Item::Literal("-"),
      num(Numeric::Month),
      Item::Literal("-"),
      num(Numeric::Day),
      separator,
      num(Numeric::Hour),
      Item::Literal(":"),
      num(Numeric::Minute),
      Item::Literal(":"),
      num(Numeric::Second),
      offset,
    ]
  }

  /// The two mail fixtures share the same fields. Vary the literals around the message and
  /// the separators before the year and zone to check that a directive consumes only its field.
  macro_rules! mail_fields {
    ([$($prefix:expr),*], $month_year:expr, $before_zone:expr, [$($suffix:expr),*]) => {
      &[
        $($prefix,)*
        fixed(Fixed::ShortWeekdayName),
        Item::Literal(","),
        Item::Space(" "),
        num(Numeric::Day),
        Item::Space(" "),
        fixed(Fixed::ShortMonthName),
        $month_year,
        num(Numeric::Year),
        Item::Space(" "),
        num(Numeric::Hour),
        Item::Literal(":"),
        num(Numeric::Minute),
        Item::Literal(":"),
        num(Numeric::Second),
        $before_zone,
        Item::Literal("GMT"),
        $($suffix,)*
      ]
    };
  }

  /// Complete date and time patterns with independent field expectations.
  static COMBINED_FIELDS: &[ParseCase] = {
    use crate::format::InternalInternal::*;
    use crate::format::Item::Literal;
    use crate::format::Item::Space;
    use crate::format::Numeric::*;
    const OFFSET_FIELDS: [Item<'static>; 12] = combined_fields(Literal("T"), fixed(Fixed::TimezoneOffset));
    const ZULU: Item<'static> = internal_fixed(TimezoneOffsetPermissive);
    const ZULU_FIELDS: ParseResult<Parsed> = parsed!(
      year: 2000, month: 1, day: 2, hour_div_12: 0, hour_mod_12: 3, minute: 4, second: 5, offset: 0
    );
    const MAIL_READING: ParseResult<Parsed> = parsed!(
      year: 2013, month: 6, day: 10, weekday: Weekday::Mon,
      hour_div_12: 0, hour_mod_12: 9, minute: 32, second: 37
    );
    const DECORATION: Item<'static> = Literal("\u{1f920}");
    &[
      // some practical examples
      (
        "2015-02-04T14:37:05+09:00",
        &OFFSET_FIELDS,
        parsed!(
            year: 2015, month: 2, day: 4, hour_div_12: 1, hour_mod_12: 2, minute: 37,
            second: 5, offset: 32400
        ),
      ),
      (
        "2015-02-04T14:37:05-09:00",
        &OFFSET_FIELDS,
        parsed!(
            year: 2015, month: 2, day: 4, hour_div_12: 1, hour_mod_12: 2, minute: 37,
            second: 5, offset: -32400
        ),
      ),
      (
        "2015-02-04T14:37:05\u{2212}09:00", // timezone offset using MINUS SIGN (U+2212)
        &OFFSET_FIELDS,
        parsed!(
            year: 2015, month: 2, day: 4, hour_div_12: 1, hour_mod_12: 2, minute: 37,
            second: 5, offset: -32400
        ),
      ),
      (
        "20150204143705567",
        &[
          num(Year),
          num(Month),
          num(Day),
          num(Hour),
          num(Minute),
          num(Second),
          internal_fixed(Nanosecond3NoDot),
        ],
        parsed!(
            year: 2015, month: 2, day: 4, hour_div_12: 1, hour_mod_12: 2, minute: 37,
            second: 5, nanosecond: 567_000_000
        ),
      ),
      (
        "Mon, 10 Jun 2013 09:32:37 GMT",
        mail_fields!([], Space(" "), Space(" "), []),
        MAIL_READING,
      ),
      (
        "\u{1f920}Mon, 10 Jun\u{1f920}2013 09:32:37  GMT\u{1f920}",
        mail_fields!([DECORATION], DECORATION, Space("  "), [DECORATION]),
        MAIL_READING,
      ),
      (
        "Sun Aug 02 13:39:15 CEST 2020",
        &[
          fixed(Fixed::ShortWeekdayName),
          Space(" "),
          fixed(Fixed::ShortMonthName),
          Space(" "),
          num(Day),
          Space(" "),
          num(Hour),
          Literal(":"),
          num(Minute),
          Literal(":"),
          num(Second),
          Space(" "),
          fixed(Fixed::TimezoneName),
          Space(" "),
          num(Year),
        ],
        parsed!(
            year: 2020, month: 8, day: 2, weekday: Weekday::Sun,
            hour_div_12: 1, hour_mod_12: 1, minute: 39, second: 15
        ),
      ),
      (
        "20060102150405",
        &[num(Year), num(Month), num(Day), num(Hour), num(Minute), num(Second)],
        parsed!(
            year: 2006, month: 1, day: 2, hour_div_12: 1, hour_mod_12: 3, minute: 4, second: 5
        ),
      ),
      (
        "3:14PM",
        &[num(Hour12), Literal(":"), num(Minute), fixed(Fixed::LowerAmPm)],
        parsed!(hour_div_12: 1, hour_mod_12: 3, minute: 14),
      ),
      (
        "12345678901234.56789",
        &[num(Timestamp), Literal("."), num(Nanosecond)],
        parsed!(nanosecond: 56_789, timestamp: 12_345_678_901_234),
      ),
      (
        "12345678901234.56789",
        &[num(Timestamp), fixed(Fixed::Nanosecond)],
        parsed!(nanosecond: 567_890_000, timestamp: 12_345_678_901_234),
      ),
      // docstring examples from `impl str::FromStr`
      ("2000-01-02T03:04:05Z", &combined_fields(Literal("T"), ZULU), ZULU_FIELDS),
      ("2000-01-02 03:04:05Z", &combined_fields(Space(" "), ZULU), ZULU_FIELDS),
    ]
  };

  #[test]
  fn test_parse_practical_examples() -> Result<(), ParseFailures> {
    verify_cases(COMBINED_FIELDS).map(drop)
  }

  /// Input text, the complete directive sequence, and the expected accumulator or parser error.
  type ParseCase = (&'static str, &'static [Item<'static>], ParseResult<Parsed>);
  /// Original fixture, all fields accumulated so far, and the parser's own result.
  type ParseReading = (&'static ParseCase, Parsed, ParseResult<()>);
  /// A mismatch retains the entire group, including fields set before a rejected directive.
  type ParseFailures = strict_test_support::PredicateFailure<Vec<ParseReading>>;

  /// Parse every fixture and compare its typed result with the stated expectation.
  fn verify_cases(cases: impl IntoIterator<Item = &'static ParseCase>) -> Result<Vec<ParseReading>, ParseFailures> {
    let observed = cases
      .into_iter()
      .map(|case| {
        let &(input, items, _) = case;
        let mut fields = Parsed::new();
        let outcome = parse(&mut fields, input, items.iter());
        (case, fields, outcome)
      })
      .collect();
    strict_test_support::ensure_that(
      observed,
      "grammar directives produce the expected fields or parse error",
      |rows: &Vec<ParseReading>| {
        rows
          .iter()
          .all(|&(case, ref fields, ref outcome)| outcome.as_ref().map(|&()| fields) == case.2.as_ref())
      },
    )
  }

  #[test]
  fn test_rfc2822() -> Result<(), strict_test_support::PredicateFailure<RfcCase>> {
    let testdates = [
      ("Tue, 20 Jan 2015 17:35:20 -0800", Ok(((2015, 1, 20), (17, 35, 20, 0), -28800))), // normal case
      ("Fri,  2 Jan 2015 17:35:20 -0800", Ok(((2015, 1, 2), (17, 35, 20, 0), -28800))),  // folding whitespace
      ("Fri, 02 Jan 2015 17:35:20 -0800", Ok(((2015, 1, 2), (17, 35, 20, 0), -28800))),  // leading zero
      (
        "Tue, 20 Jan 2015 17:35:20 -0800 (UTC)",
        Ok(((2015, 1, 20), (17, 35, 20, 0), -28800)),
      ), // trailing comment
      (
        r"Tue, 20 Jan 2015 17:35:20 -0800 ( (UTC ) (\( (a)\(( \t ) ) \\( \) ))",
        Ok(((2015, 1, 20), (17, 35, 20, 0), -28800)),
      ), // complex trailing comment
      (r"Tue, 20 Jan 2015 17:35:20 -0800 (UTC\)", Err(TOO_LONG)),                        /* incorrect comment, not enough closing
                                                                                          * parentheses */
      (
        "Tue, 20 Jan 2015 17:35:20 -0800 (UTC)\t \r\n(Anothercomment)",
        Ok(((2015, 1, 20), (17, 35, 20, 0), -28800)),
      ), // multiple comments
      ("Tue, 20 Jan 2015 17:35:20 -0800 (UTC) ", Err(TOO_LONG)), // trailing whitespace after comment
      ("20 Jan 2015 17:35:20 -0800", Ok(((2015, 1, 20), (17, 35, 20, 0), -28800))), // no day of week
      ("20 JAN 2015 17:35:20 -0800", Ok(((2015, 1, 20), (17, 35, 20, 0), -28800))), // upper case month
      ("Tue, 20 Jan 2015 17:35 -0800", Ok(((2015, 1, 20), (17, 35, 0, 0), -28800))), // no second
      ("11 Sep 2001 09:45:00 +0000", Ok(((2001, 9, 11), (9, 45, 0, 0), 0))),
      ("11 Sep 2001 09:45:00 EST", Ok(((2001, 9, 11), (9, 45, 0, 0), -18000))),
      ("11 Sep 2001 09:45:00 GMT", Ok(((2001, 9, 11), (9, 45, 0, 0), 0))),
      ("30 Feb 2015 17:35:20 -0800", Err(OUT_OF_RANGE)),      // bad day of month
      ("Tue, 20 Jan 2015", Err(TOO_SHORT)),                   // omitted fields
      ("Tue, 20 Avr 2015 17:35:20 -0800", Err(INVALID)),      // bad month name
      ("Tue, 20 Jan 2015 25:35:20 -0800", Err(OUT_OF_RANGE)), // bad hour
      ("Tue, 20 Jan 2015 7:35:20 -0800", Err(INVALID)),       // bad # of digits in hour
      ("Tue, 20 Jan 2015 17:65:20 -0800", Err(OUT_OF_RANGE)), // bad minute
      ("Tue, 20 Jan 2015 17:35:90 -0800", Err(OUT_OF_RANGE)), // bad second
      ("Tue, 20 Jan 2015 17:35:20 -0890", Err(OUT_OF_RANGE)), // bad offset
      ("6 Jun 1944 04:00:00Z", Err(INVALID)),                 // bad offset (zulu not allowed)
      // named timezones that have specific timezone offsets
      // see https://www.rfc-editor.org/rfc/rfc2822#section-4.3
      ("Tue, 20 Jan 2015 17:35:20 GMT", Ok(((2015, 1, 20), (17, 35, 20, 0), 0))),
      ("Tue, 20 Jan 2015 17:35:20 UT", Ok(((2015, 1, 20), (17, 35, 20, 0), 0))),
      ("Tue, 20 Jan 2015 17:35:20 ut", Ok(((2015, 1, 20), (17, 35, 20, 0), 0))),
      ("Tue, 20 Jan 2015 17:35:20 EDT", Ok(((2015, 1, 20), (17, 35, 20, 0), -14400))),
      ("Tue, 20 Jan 2015 17:35:20 EST", Ok(((2015, 1, 20), (17, 35, 20, 0), -18000))),
      ("Tue, 20 Jan 2015 17:35:20 CDT", Ok(((2015, 1, 20), (17, 35, 20, 0), -18000))),
      ("Tue, 20 Jan 2015 17:35:20 CST", Ok(((2015, 1, 20), (17, 35, 20, 0), -21600))),
      ("Tue, 20 Jan 2015 17:35:20 MDT", Ok(((2015, 1, 20), (17, 35, 20, 0), -21600))),
      ("Tue, 20 Jan 2015 17:35:20 MST", Ok(((2015, 1, 20), (17, 35, 20, 0), -25200))),
      ("Tue, 20 Jan 2015 17:35:20 PDT", Ok(((2015, 1, 20), (17, 35, 20, 0), -25200))),
      ("Tue, 20 Jan 2015 17:35:20 PST", Ok(((2015, 1, 20), (17, 35, 20, 0), -28800))),
      ("Tue, 20 Jan 2015 17:35:20 pst", Ok(((2015, 1, 20), (17, 35, 20, 0), -28800))),
      // named single-letter military timezones must fallback to +0000
      ("Tue, 20 Jan 2015 17:35:20 Z", Ok(((2015, 1, 20), (17, 35, 20, 0), 0))),
      ("Tue, 20 Jan 2015 17:35:20 A", Ok(((2015, 1, 20), (17, 35, 20, 0), 0))),
      ("Tue, 20 Jan 2015 17:35:20 a", Ok(((2015, 1, 20), (17, 35, 20, 0), 0))),
      ("Tue, 20 Jan 2015 17:35:20 K", Ok(((2015, 1, 20), (17, 35, 20, 0), 0))),
      ("Tue, 20 Jan 2015 17:35:20 k", Ok(((2015, 1, 20), (17, 35, 20, 0), 0))),
      // named single-letter timezone "J" is specifically not valid
      ("Tue, 20 Jan 2015 17:35:20 J", Err(INVALID)),
      ("Tue, 20 Jan 2015 17:35:20 -0890", Err(OUT_OF_RANGE)), // bad offset minutes
      ("Tue, 20 Jan 2015 17:35:20Z", Err(INVALID)),           // bad offset: zulu not allowed
      ("Tue, 20 Jan 2015 17:35:20 Zulu", Err(INVALID)),       // bad offset: zulu not allowed
      ("Tue, 20 Jan 2015 17:35:20 ZULU", Err(INVALID)),       // bad offset: zulu not allowed
      ("Tue, 20 Jan 2015 17:35:20 \u{2212}0800", Err(INVALID)), /* bad offset: timezone offset using MINUS SIGN (U+2212), not specified
                                                               * for RFC 2822 */
      ("Tue, 20 Jan 2015 17:35:20 0800", Err(INVALID)),          // missing offset sign
      ("Tue, 20 Jan 2015 17:35:20 HAS", Err(INVALID)),           // bad named timezone
      ("Tue, 20 Jan 2015\u{1f608}17:35:20 -0800", Err(INVALID)), // bad character!
    ];
    testdates.into_iter().try_for_each(|(input, expected)| {
      let mut fields = Parsed::new();
      let parsed = parse(&mut fields, input, once(Item::Fixed(Fixed::RFC2822))).and_then(|()| fields.resolve_datetime());
      check_rfc(input, parsed, &expected).map(drop)
    })
  }

  #[test]
  fn parse_rfc850() -> Result<(), strict_test_support::PredicateFailure<Rfc850Case>> {
    const RFC850_FMT: &str = "%A, %d-%b-%y %T GMT";
    let weekdays = [
      (6, "Sunday, 06-Nov-94 08:49:37 GMT"),
      (7, "Monday, 07-Nov-94 08:49:37 GMT"),
      (8, "Tuesday, 08-Nov-94 08:49:37 GMT"),
      (9, "Wednesday, 09-Nov-94 08:49:37 GMT"),
      (10, "Thursday, 10-Nov-94 08:49:37 GMT"),
      (11, "Friday, 11-Nov-94 08:49:37 GMT"),
      (12, "Saturday, 12-Nov-94 08:49:37 GMT"),
    ];
    let test_dates_fail = [
      "Saturday, 12-Nov-94 08:49:37",
      "Saturday, 12-Nov-94 08:49:37 Z",
      "Saturday, 12-Nov-94 08:49:37 GMTTTT",
      "Saturday, 12-Nov-94 08:49:37 gmt",
      "Saturday, 12-Nov-94 08:49:37 +08:00",
      "Caturday, 12-Nov-94 08:49:37 GMT",
      "Saturday, 99-Nov-94 08:49:37 GMT",
      "Saturday, 12-Nov-2000 08:49:37 GMT",
      "Saturday, 12-Mop-94 08:49:37 GMT",
      "Saturday, 12-Nov-94 28:49:37 GMT",
      "Saturday, 12-Nov-94 08:99:37 GMT",
      "Saturday, 12-Nov-94 08:49:99 GMT",
    ];
    let matches_input = |sample: &Rfc850Case| {
      let Some(expected_day) = sample.day else {
        return sample.decoded.is_err();
      };
      let Ok(instant) = sample.decoded else { return false };
      sample.encoded.as_ref().is_none_or(|written| written.matches(sample.input))
        && Some(instant) == NaiveDate::from_ymd_opt(1994, 11, expected_day).and_then(|calendar| calendar.and_hms_opt(8, 49, 37))
    };
    weekdays
      .into_iter()
      .map(|(day, text)| (text, Some(day)))
      .chain(test_dates_fail.into_iter().map(|text| (text, None)))
      .try_for_each(|(input, day)| {
        let decoded = NaiveDateTime::parse_from_str(input, RFC850_FMT);
        let reading = Rfc850Case {
          input,
          day,
          decoded,
          #[cfg(feature = "alloc")]
          encoded: decoded
            .ok()
            .map(|instant| DisplayReading::record(&instant.format_with_pattern(RFC850_FMT))),
          #[cfg(not(feature = "alloc"))]
          encoded: None,
        };
        strict_test_support::ensure_that(
          reading,
          "RFC 850 validates each weekday, field and the literal GMT suffix",
          matches_input,
        )
        .map(drop)
      })
  }

  /// A sample's RFC 850 spelling and both conversion outcomes.
  #[derive(Debug)]
  struct Rfc850Case {
    /// Source text supplied to the parser.
    input:   &'static str,
    /// Expected day when the spelling should be accepted.
    day:     Option<u32>,
    /// Parsed calendar value or its precise failure.
    decoded: ParseResult<NaiveDateTime>,
    /// Text and writer outcome when formatting a decoded date.
    encoded: Option<DisplayReading>,
  }

  #[test]
  fn test_rfc3339() -> Result<(), strict_test_support::PredicateFailure<RfcCase>> {
    let testdates = [
      ("2015-01-20T17:35:20-08:00", Ok(((2015, 1, 20), (17, 35, 20, 0), -28800))), // normal case
      ("2015-01-20T17:35:20\u{2212}08:00", Ok(((2015, 1, 20), (17, 35, 20, 0), -28800))), // normal case with MINUS SIGN (U+2212)
      ("1944-06-06T04:04:00Z", Ok(((1944, 6, 6), (4, 4, 0, 0), 0))),               // D-day
      ("2001-09-11T09:45:00-08:00", Ok(((2001, 9, 11), (9, 45, 0, 0), -28800))),
      (
        "2015-01-20T17:35:20.001-08:00",
        Ok(((2015, 1, 20), (17, 35, 20, 1_000_000), -28800)),
      ),
      (
        "2015-01-20T17:35:20.001\u{2212}08:00",
        Ok(((2015, 1, 20), (17, 35, 20, 1_000_000), -28800)),
      ), // with MINUS SIGN (U+2212)
      (
        "2015-01-20T17:35:20.000031-08:00",
        Ok(((2015, 1, 20), (17, 35, 20, 31_000), -28800)),
      ),
      ("2015-01-20T17:35:20.000000004-08:00", Ok(((2015, 1, 20), (17, 35, 20, 4), -28800))),
      (
        "2015-01-20T17:35:20.000000004\u{2212}08:00",
        Ok(((2015, 1, 20), (17, 35, 20, 4), -28800)),
      ), // with MINUS SIGN (U+2212)
      (
        "2015-01-20T17:35:20.000000000452-08:00",
        Ok(((2015, 1, 20), (17, 35, 20, 0), -28800)),
      ), // too small
      (
        "2015-01-20T17:35:20.000000000452\u{2212}08:00",
        Ok(((2015, 1, 20), (17, 35, 20, 0), -28800)),
      ), // too small with MINUS SIGN (U+2212)
      ("2023-11-05T01:30:00-04:00", Ok(((2023, 11, 5), (1, 30, 0, 0), -14400))), // ambiguous timestamp
      ("2015-01-20 17:35:20-08:00", Ok(((2015, 1, 20), (17, 35, 20, 0), -28800))), // without 'T'
      ("2015-01-20_17:35:20-08:00", Err(INVALID)),                               // wrong date time separator
      ("2015/01/20T17:35:20.001-08:00", Err(INVALID)),                           // wrong separator char YM
      ("2015-01/20T17:35:20.001-08:00", Err(INVALID)),                           // wrong separator char MD
      ("2015-01-20T17-35-20.001-08:00", Err(INVALID)),                           // wrong separator char HM
      ("2015-01-20T17-35:20.001-08:00", Err(INVALID)),                           // wrong separator char MS
      ("-01-20T17:35:20-08:00", Err(INVALID)),                                   // missing year
      ("99-01-20T17:35:20-08:00", Err(INVALID)),                                 // bad year format
      ("99999-01-20T17:35:20-08:00", Err(INVALID)),                              // bad year value
      ("-2000-01-20T17:35:20-08:00", Err(INVALID)),                              // bad year value
      ("2015-00-30T17:35:20-08:00", Err(OUT_OF_RANGE)),                          // bad month value
      ("2015-02-30T17:35:20-08:00", Err(OUT_OF_RANGE)),                          // bad day of month value
      ("2015-01-20T25:35:20-08:00", Err(OUT_OF_RANGE)),                          // bad hour value
      ("2015-01-20T17:65:20-08:00", Err(OUT_OF_RANGE)),                          // bad minute value
      ("2015-01-20T17:35:90-08:00", Err(OUT_OF_RANGE)),                          // bad second value
      ("2015-01-20T17:35:20-24:00", Err(OUT_OF_RANGE)),                          // bad offset value
      ("15-01-20T17:35:20-08:00", Err(INVALID)),                                 // bad year format
      ("15-01-20T17:35:20-08:00:00", Err(INVALID)),                              // bad year format, bad offset format
      ("2015-01-20T17:35:2008:00", Err(INVALID)),                                // missing offset sign
      ("2015-01-20T17:35:20 08:00", Err(INVALID)),                               // missing offset sign
      ("2015-01-20T17:35:20Zulu", Err(TOO_LONG)),                                // bad offset format
      ("2015-01-20T17:35:20 Zulu", Err(INVALID)),                                // bad offset format
      ("2015-01-20T17:35:20GMT", Err(INVALID)),                                  // bad offset format
      ("2015-01-20T17:35:20 GMT", Err(INVALID)),                                 // bad offset format
      ("2015-01-20T17:35:20+GMT", Err(INVALID)),                                 // bad offset format
      ("2015-01-20T17:35:20++08:00", Err(INVALID)),                              // bad offset format
      ("2015-01-20T17:35:20--08:00", Err(INVALID)),                              // bad offset format
      ("2015-01-20T17:35:20\u{2212}\u{2212}08:00", Err(INVALID)),                // bad offset format with MINUS SIGN (U+2212)
      ("2015-01-20T17:35:20\u{b1}08:00", Err(INVALID)),                          // bad offset sign
      ("2015-01-20T17:35:20-08-00", Err(INVALID)),                               // bad offset separator
      ("2015-01-20T17:35:20-08;00", Err(INVALID)),                               // bad offset separator
      ("2015-01-20T17:35:20-0800", Err(INVALID)),                                // bad offset separator
      ("2015-01-20T17:35:20-08:0", Err(TOO_SHORT)),                              // bad offset minutes
      ("2015-01-20T17:35:20-08:AA", Err(INVALID)),                               // bad offset minutes
      ("2015-01-20T17:35:20-08:ZZ", Err(INVALID)),                               // bad offset minutes
      ("2015-01-20T17:35:20.001-08 : 00", Err(INVALID)),                         // bad offset separator
      ("2015-01-20T17:35:20-08:00:00", Err(TOO_LONG)),                           // bad offset format
      ("2015-01-20T17:35:20+08:", Err(TOO_SHORT)),                               // bad offset format
      ("2015-01-20T17:35:20-08:", Err(TOO_SHORT)),                               // bad offset format
      ("2015-01-20T17:35:20\u{2212}08:", Err(TOO_SHORT)),                        // bad offset format with MINUS SIGN (U+2212)
      ("2015-01-20T17:35:20-08", Err(TOO_SHORT)),                                // bad offset format
      ("2015-01-20T", Err(TOO_SHORT)),                                           // missing HMS
      ("2015-01-20T00:00:1", Err(TOO_SHORT)),                                    // missing complete S
      ("2015-01-20T00:00:1-08:00", Err(INVALID)),                                // missing complete S
    ];
    testdates
      .into_iter()
      .try_for_each(|(input, expected)| check_rfc(input, DateTime::parse_from_rfc3339(input), &expected).map(drop))
  }

  /// Calendar, visible time (including leap nanoseconds), and seconds east of UTC.
  type RfcFields = ((i32, u32, u32), (u32, u32, u32, u32), i32);

  /// The wire input, parsed offset datetime, and expected fields or exact parser error.
  type RfcCase = (&'static str, ParseResult<DateTime<FixedOffset>>, ParseResult<RfcFields>);

  /// Assert the complete decoded calendar, including the offset which instant equality ignores.
  fn check_rfc(
    input: &'static str,
    decoded: ParseResult<DateTime<FixedOffset>>,
    expected: &ParseResult<RfcFields>,
  ) -> Result<RfcCase, strict_test_support::PredicateFailure<RfcCase>> {
    use crate::Datelike as _;
    strict_test_support::ensure_that(
      (input, decoded, *expected),
      "RFC fields and rejection reason match the wire input",
      |&(_, ref result, fields)| {
        result
          .as_ref()
          .map(|instant| {
            (
              (instant.year(), instant.month(), instant.day()),
              (instant.hour(), instant.minute(), instant.second(), instant.nanosecond()),
              instant.offset().local_minus_utc(),
            )
          })
          .map_err(|&failure| failure)
          == fields
      },
    )
  }

  /// The parsed civil date and time, or its native field error.
  type ParsedCivilTime = ParseResult<NaiveDateTime>;

  #[test]
  fn test_issue_1010() -> Result<(), strict_test_support::ComparisonFailure<ParsedCivilTime, ParsedCivilTime>> {
    let parsed = NaiveDateTime::parse_from_str(
      "\u{c}SUN\u{e}\u{3000}\0m@J\u{3000}\0\u{3000}\0m\u{c}!\u{c}\u{b}\u{c}\u{c}\u{c}\u{c}%A\u{c}\u{b}\0SU\u{c}\u{c}",
      "\u{c}\u{c}%A\u{c}\u{b}\0SUN\u{c}\u{c}\u{c}SUNN\u{c}\u{c}\u{c}SUN\u{c}\u{c}!\u{c}\u{b}\u{c}\u{c}\u{c}\u{c}%A\u{c}\u{b}%a",
    );
    strict_test_support::ensure_eq(
      parsed,
      Err(ParseError(ParseErrorKind::Invalid)),
      "malformed Unicode weekday input reports an invalid field",
    )
    .map(drop)
  }
}
