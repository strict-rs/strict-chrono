// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! Scanners shared by the date and time parsers.

use super::BAD_FORMAT;
use super::INVALID;
use super::OUT_OF_RANGE;
use super::ParseResult;
use super::TOO_SHORT;
use crate::Month;
use crate::Weekday;

/// Read between `min` and `max` ASCII digits, keeping the unconsumed suffix.
///
/// A zero minimum permits an empty number. After the minimum, a non-digit ends the field and
/// remains in the suffix. Reaching the maximum leaves any further digits for the next directive.
/// Distinguish a short input from a non-digit in a required position, and report an overflow as
/// soon as the prefix exceeds `i64`.
pub(super) fn number(input: &str, min: usize, max: usize) -> ParseResult<(&str, i64)> {
  if min > max {
    return Err(BAD_FORMAT);
  }
  if input.len() < min {
    return Err(TOO_SHORT);
  }

  // Capture the remainder before examining a character. A non-digit may be a multi-byte UTF-8
  // character and must be returned whole to the next scanner.
  let mut chars = input.chars();
  let mut total = 0_i64;
  for index in 0..max {
    let remaining = chars.as_str();
    let Some(character) = chars.next() else { break };
    let Some(digit) = character.to_digit(10) else {
      return if index < min {
        Err(INVALID)
      } else {
        Ok((remaining, total))
      };
    };
    total = total
      .checked_mul(10)
      .and_then(|prefix| prefix.checked_add(i64::from(digit)))
      .ok_or(OUT_OF_RANGE)?;
  }
  Ok((chars.as_str(), total))
}

/// Scale decimal digits to nanoseconds using their consumed width, including leading zeros.
///
/// A fraction such as `001` represents one millisecond. The numeric value alone cannot
/// distinguish it from `1`, which represents one tenth of a second.
fn scaled_fraction(input: &str, min: usize, max: usize) -> ParseResult<(&str, u32)> {
  /// Nanoseconds per unit at each supported decimal precision.
  const SCALE: [u32; 10] = [0, 100_000_000, 10_000_000, 1_000_000, 100_000, 10_000, 1_000, 100, 10, 1];
  let (remaining, fraction) = number(input, min, max)?;
  let width = input.len().checked_sub(remaining.len()).ok_or(OUT_OF_RANGE)?;
  let scale = SCALE.get(width).ok_or(OUT_OF_RANGE)?;
  let nanos = u32::try_from(fraction)
    .ok()
    .and_then(|digits| digits.checked_mul(*scale))
    .ok_or(OUT_OF_RANGE)?;
  Ok((remaining, nanos))
}

/// Consume a nonempty decimal fraction and return its whole nanoseconds.
///
/// Consume every consecutive digit so the following directive sees the true suffix. Use only
/// the first nine digits and truncate without rounding, even when later digits are nonzero.
pub(super) fn nanosecond(input: &str) -> ParseResult<(&str, u32)> {
  let (remaining, nanos) = scaled_fraction(input, 1, 9)?;
  Ok((remaining.trim_start_matches(|ch: char| ch.is_ascii_digit()), nanos))
}

/// Consume exactly the requested number of fractional digits and scale them to nanoseconds.
///
/// Unlike the variable-width scanner, this leaves any extra digits in the suffix for the next
/// directive.
pub(super) fn nanosecond_fixed(input: &str, digits: usize) -> ParseResult<(&str, i64)> {
  let (remaining, nanos) = scaled_fraction(input, digits, digits)?;
  Ok((remaining, i64::from(nanos)))
}

/// Read the three case-insensitive ASCII initials used by English calendar names.
fn calendar_prefix(input: &str) -> ParseResult<(&str, [u8; 3])> {
  let prefix = input.as_bytes().first_chunk::<3>().ok_or(TOO_SHORT)?;
  let (_, remaining) = input.split_at_checked(3).ok_or(INVALID)?;
  Ok((remaining, prefix.map(|byte| byte.to_ascii_lowercase())))
}

/// Prefer the full English calendar name when its entire suffix matches the abbreviation.
///
/// A partial suffix remains in the input after a successful abbreviation. This lets the
/// enclosing format decide whether the remaining text is valid.
fn calendar_suffix<'a>(remaining: &'a str, full_name: &str) -> &'a str {
  let Some(suffix) = full_name.get(3..) else { return remaining };
  match remaining.split_at_checked(suffix.len()) {
    Some((candidate, tail)) if candidate.eq_ignore_ascii_case(suffix) => tail,
    _ => remaining,
  }
}

/// Read an English three-letter month abbreviation.
pub(super) fn short_month(input: &str) -> ParseResult<(&str, Month)> {
  let (remaining, initials) = calendar_prefix(input)?;
  let month = match &initials {
    b"jan" => Month::January,
    b"feb" => Month::February,
    b"mar" => Month::March,
    b"apr" => Month::April,
    b"may" => Month::May,
    b"jun" => Month::June,
    b"jul" => Month::July,
    b"aug" => Month::August,
    b"sep" => Month::September,
    b"oct" => Month::October,
    b"nov" => Month::November,
    b"dec" => Month::December,
    _ => return Err(INVALID),
  };
  Ok((remaining, month))
}

/// Read an English weekday abbreviation.
pub(super) fn short_weekday(input: &str) -> ParseResult<(&str, Weekday)> {
  let (remaining, initials) = calendar_prefix(input)?;
  let weekday = match &initials {
    b"mon" => Weekday::Mon,
    b"tue" => Weekday::Tue,
    b"wed" => Weekday::Wed,
    b"thu" => Weekday::Thu,
    b"fri" => Weekday::Fri,
    b"sat" => Weekday::Sat,
    b"sun" => Weekday::Sun,
    _ => return Err(INVALID),
  };
  Ok((remaining, weekday))
}

/// Read a month, preferring its full English name when present.
pub(super) fn short_or_long_month(input: &str) -> ParseResult<(&str, Month)> {
  let (remaining, month) = short_month(input)?;
  Ok((calendar_suffix(remaining, month.name()), month))
}

/// Read a weekday, preferring its full English name when present.
pub(super) fn short_or_long_weekday(input: &str) -> ParseResult<(&str, Weekday)> {
  let (remaining, weekday) = short_weekday(input)?;
  Ok((calendar_suffix(remaining, weekday.name()), weekday))
}

/// Consume exactly one expected character.
pub(super) fn char(input: &str, expected: char) -> ParseResult<&str> {
  if input.is_empty() {
    Err(TOO_SHORT)
  } else {
    input.strip_prefix(expected).ok_or(INVALID)
  }
}

/// Consume a nonempty run of whitespace.
pub(super) fn space(input: &str) -> ParseResult<&str> {
  if input.is_empty() {
    return Err(TOO_SHORT);
  }
  let remaining = input.trim_start();
  if remaining.len() == input.len() {
    Err(INVALID)
  } else {
    Ok(remaining)
  }
}

/// The offset grammars accepted by the format and fixed-offset parsers.
#[derive(Clone, Copy, Debug)]
pub(super) enum OffsetSyntax {
  /// Signed hours and minutes with optional colons or whitespace.
  Numeric,
  /// Numeric offset or a case-insensitive Zulu designator.
  WithZulu,
  /// Zulu or a signed offset whose minutes may be omitted.
  OptionalMinutes,
  /// RFC 3339 requires a colon in a numeric offset.
  Rfc3339,
  /// RFC 2822 numeric offsets require four contiguous digits and an ASCII sign.
  Rfc2822,
}

impl OffsetSyntax {
  /// Read an offset in seconds east of UTC and retain the unconsumed suffix.
  ///
  /// The grammar controls which separators are accepted, whether `Z` is recognized, and whether
  /// an offset ending immediately after the hours can omit minutes. This scanner checks the
  /// minute field. A caller constructing a `FixedOffset` also checks the total range.
  pub(super) fn scan(self, input: &str) -> ParseResult<(&str, i32)> {
    if matches!(self, Self::WithZulu | Self::OptionalMinutes | Self::Rfc3339)
      && let Some(remaining) = input.strip_prefix(['Z', 'z'])
    {
      return Ok((remaining, 0));
    }
    let mut chars = input.chars();
    let seconds_per_minute = match chars.next() {
      Some('+') => 60,
      Some('-') => -60,
      Some('\u{2212}') if !matches!(self, Self::Rfc2822) => -60,
      Some(_) => return Err(INVALID),
      None => return Err(TOO_SHORT),
    };
    let (after_hours, hours) = number(chars.as_str(), 2, 2)?;
    let minute_input = match self {
      Self::Rfc3339 => char(after_hours, ':')?,
      Self::Rfc2822 => after_hours,
      Self::Numeric | Self::WithZulu | Self::OptionalMinutes => after_hours.trim_start_matches(|ch: char| ch == ':' || ch.is_whitespace()),
    };
    let (remaining, minutes) = if matches!(self, Self::OptionalMinutes) && minute_input.is_empty() {
      (minute_input, 0)
    } else {
      number(minute_input, 2, 2)?
    };
    if minutes >= 60 {
      return Err(OUT_OF_RANGE);
    }
    let seconds = hours
      .checked_mul(60)
      .and_then(|whole| whole.checked_add(minutes))
      .and_then(|total| total.checked_mul(seconds_per_minute))
      .and_then(|total| i32::try_from(total).ok())
      .ok_or(OUT_OF_RANGE)?;
    Ok((remaining, seconds))
  }
}

/// Read a numeric or named RFC 2822 offset.
///
/// RFC 2822 treats the obsolete single-letter military designators other than `J` as an unknown
/// local offset. The parser uses zero for these designators, while `UT`, `GMT`, and the named
/// North American zones retain their defined offsets.
#[allow(
  clippy::single_call_fn,
  reason = "isolates obsolete RFC 2822 named offsets and military designators from the numeric offset scanner"
)]
pub(super) fn timezone_offset_2822(input: &str) -> ParseResult<(&str, i32)> {
  /// Historical zone names and their signed offsets in seconds.
  const ZONES: [(&str, i32); 10] = [
    ("UT", 0),
    ("GMT", 0),
    ("EDT", -14_400),
    ("EST", -18_000),
    ("CDT", -18_000),
    ("CST", -21_600),
    ("MDT", -21_600),
    ("MST", -25_200),
    ("PDT", -25_200),
    ("PST", -28_800),
  ];
  let length = input.bytes().take_while(u8::is_ascii_alphabetic).count();
  if length == 0 {
    return OffsetSyntax::Rfc2822.scan(input);
  }
  let (name, remaining) = input.split_at_checked(length).ok_or(INVALID)?;
  if name.len() == 1 && !name.eq_ignore_ascii_case("J") {
    return Ok((remaining, 0));
  }
  let (_, seconds) = ZONES
    .into_iter()
    .find(|&(zone, _)| name.eq_ignore_ascii_case(zone))
    .ok_or(INVALID)?;
  Ok((remaining, seconds))
}

/// Consume an RFC 2822 comment and any preceding whitespace.
#[allow(
  clippy::single_call_fn,
  reason = "keeps nested parentheses and quoted-pair handling out of RFC 2822 field accumulation"
)]
pub(super) fn comment_2822(input: &str) -> ParseResult<&str> {
  let trimmed = input.trim_start();
  let inner = char(trimmed, '(')?;
  let mut chars = inner.chars();
  let mut depth = 1_usize;
  while let Some(character) = chars.next() {
    match character {
      // A quoted pair consumes the next character regardless of its meaning.
      '\\' if chars.next().is_none() => return Err(TOO_SHORT),
      '(' => depth = depth.checked_add(1).ok_or(OUT_OF_RANGE)?,
      ')' if depth == 1 => return Ok(chars.as_str()),
      ')' => depth = depth.checked_sub(1).ok_or(INVALID)?,
      _ => {}
    }
  }
  Err(TOO_SHORT)
}

#[cfg(test)]
mod tests {
  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_that;

  use super::OffsetSyntax;
  use super::comment_2822;
  use super::nanosecond;
  use super::nanosecond_fixed;
  use super::number;
  use super::short_or_long_month;
  use super::short_or_long_weekday;
  use super::timezone_offset_2822;
  use crate::Month;
  use crate::Weekday;
  use crate::format::BAD_FORMAT;
  use crate::format::INVALID;
  use crate::format::OUT_OF_RANGE;
  use crate::format::ParseError;
  use crate::format::ParseResult;
  use crate::format::TOO_SHORT;

  /// Inputs, their expected results, and the complete scanner observations.
  type Observations<Input, Output> = Vec<(Input, ParseResult<Output>, ParseResult<Output>)>;
  /// Native failure of a scanner table.
  type Failure<Input, Output> = PredicateFailure<Observations<Input, Output>>;
  /// Unconsumed input and the decoded field.
  type Field<Output> = (&'static str, Output);
  /// Complete observations from a checked scanner table.
  type Checked<Input, Output> = Result<Observations<Input, Output>, Failure<Input, Output>>;
  /// Terminal test of a scanner that returns a field and its unconsumed input.
  type FieldTest<Input, Output> = Result<(), Failure<Input, Field<Output>>>;

  /// Compare every scanner result, including its precise parse error and remainder.
  fn check<Input: Copy, Output: PartialEq>(
    cases: impl IntoIterator<Item = (Input, ParseResult<Output>)>,
    scan: impl Fn(Input) -> ParseResult<Output>,
  ) -> Checked<Input, Output> {
    let readings = cases
      .into_iter()
      .map(|(input, expected)| (input, expected, scan(input)))
      .collect();
    ensure_that(
      readings,
      "scanner result, error kind and remaining input",
      |rows: &Observations<Input, Output>| rows.iter().all(|sample| sample.1 == sample.2),
    )
  }

  #[test]
  fn test_rfc2822_comments() -> Result<(), Failure<&'static str, &'static str>> {
    check(
      [
        ("", Err(TOO_SHORT)),
        (" ", Err(TOO_SHORT)),
        ("x", Err(INVALID)),
        ("(", Err(TOO_SHORT)),
        ("()", Ok("")),
        (" \r\n\t()", Ok("")),
        ("() ", Ok(" ")),
        ("()z", Ok("z")),
        ("(x)", Ok("")),
        ("(())", Ok("")),
        ("((()))", Ok("")),
        ("(x(x(x)x)x)", Ok("")),
        ("( x ( x ( x ) x ) x )", Ok("")),
        (r"(\)", Err(TOO_SHORT)),
        (r"(\()", Ok("")),
        (r"(\))", Ok("")),
        (r"(\\)", Ok("")),
        ("(()())", Ok("")),
        ("( x ( x ) x ( x ) x )", Ok("")),
        ("(\\\u{e9})tail", Ok("tail")),
        ("(\\", Err(TOO_SHORT)),
      ],
      comment_2822,
    )
    .map(drop)
  }

  #[test]
  fn test_timezone_offset_2822() -> FieldTest<&'static str, i32> {
    check(
      [
        ("cSt", Ok(("", -21_600))),
        ("pSt", Ok(("", -28_800))),
        ("mSt", Ok(("", -25_200))),
        ("-1551", Ok(("", -57_060))),
        ("Gp", Err(INVALID)),
        ("Z!", Ok(("!", 0))),
        ("J", Err(INVALID)),
        ("a", Ok(("", 0))),
        ("Y", Ok(("", 0))),
        ("UT", Ok(("", 0))),
        ("GmT ", Ok((" ", 0))),
        ("EDT", Ok(("", -14_400))),
        ("eSt", Ok(("", -18_000))),
        ("CDT", Ok(("", -18_000))),
        ("MDT", Ok(("", -21_600))),
        ("pDt", Ok(("", -25_200))),
        ("\u{2212}0100", Err(INVALID)),
        ("+0060", Err(OUT_OF_RANGE)),
      ],
      timezone_offset_2822,
    )
    .map(drop)
  }

  /// Calendar-name source, retained suffix, and independently expected calendar value.
  type NameCase<Calendar> = (&'static str, &'static str, Calendar);

  /// Scanner input and the expected field or error after consuming the name.
  type NameReading<Calendar> = (&'static str, ParseResult<Field<Calendar>>);

  /// Successful name cases preserve the entire unconsumed suffix. Rejected cases retain the
  /// exact distinction between truncated and invalid prefixes.
  fn name_cases<Calendar>(
    complete: impl IntoIterator<Item = (&'static str, Calendar)>,
    prefixes: impl IntoIterator<Item = NameCase<Calendar>>,
    rejected: impl IntoIterator<Item = (&'static str, ParseError)>,
  ) -> impl Iterator<Item = NameReading<Calendar>> {
    complete
      .into_iter()
      .map(|(input, calendar)| (input, Ok(("", calendar))))
      .chain(
        prefixes
          .into_iter()
          .map(|(input, rest, calendar)| (input, Ok((rest, calendar)))),
      )
      .chain(rejected.into_iter().map(|(input, failure)| (input, Err(failure))))
  }

  #[test]
  fn test_short_or_long_month() -> FieldTest<&'static str, Month> {
    let abbreviations = [
      ("JUn", Month::June),
      ("mAy", Month::May),
      ("AuG", Month::August),
      ("JUl", Month::July),
      ("mAr", Month::March),
      ("Jan", Month::January),
    ];
    let full_names = [
      ("September", Month::September),
      ("November", Month::November),
      ("December", Month::December),
    ];
    let names = name_cases(
      abbreviations.into_iter().chain(full_names),
      [
        ("Apr\u{e2}", "\u{e2}", Month::April),
        ("FeBRUary!", "!", Month::February),
        ("Octob", "ob", Month::October),
      ],
      [("Ju", TOO_SHORT), ("Jx\u{e9}", INVALID), ("Bad", INVALID)],
    );
    check(names, short_or_long_month).map(drop)
  }

  #[test]
  fn test_short_or_long_weekday() -> FieldTest<&'static str, Weekday> {
    let names = name_cases(
      [
        ("thu", Weekday::Thu),
        ("MONday", Weekday::Mon),
        ("Tuesday", Weekday::Tue),
        ("Wednesday", Weekday::Wed),
        ("Friday", Weekday::Fri),
      ],
      [
        ("sAtu", "u", Weekday::Sat),
        ("Sunday!", "!", Weekday::Sun),
        ("Wedn\u{e9}", "n\u{e9}", Weekday::Wed),
      ],
      [("Wx", TOO_SHORT), ("Bad", INVALID)],
    );
    check(names, short_or_long_weekday).map(drop)
  }

  #[test]
  fn test_nanosecond_fixed() -> FieldTest<(&'static str, usize), i64> {
    check(
      [
        (("", 0), Ok(("", 0))),
        (("", 1), Err(TOO_SHORT)),
        (("1234", 3), Ok(("4", 123_000_000))),
        (("000010", 6), Ok(("", 10_000))),
        (("1234567890", 10), Err(OUT_OF_RANGE)),
      ],
      |(input, digits)| nanosecond_fixed(input, digits),
    )
    .map(drop)
  }

  #[test]
  fn test_nanosecond() -> FieldTest<&'static str, u32> {
    check(
      [
        ("2\u{d9}", Ok(("\u{d9}", 200_000_000))),
        ("8", Ok(("", 800_000_000))),
        ("123456789012tail", Ok(("tail", 123_456_789))),
        ("", Err(TOO_SHORT)),
        ("x", Err(INVALID)),
      ],
      nanosecond,
    )
    .map(drop)
  }

  #[test]
  fn number_preserves_width_remainder_and_overflow_order() -> FieldTest<(&'static str, usize, usize), i64> {
    check(
      [
        (("123x", 1, 2), Ok(("3x", 12))),
        (("1\u{e9}", 1, 4), Ok(("\u{e9}", 1))),
        (("x", 0, 1), Ok(("x", 0))),
        (("1", 2, 3), Err(TOO_SHORT)),
        (("1x", 2, 3), Err(INVALID)),
        (("7", 2, 1), Err(BAD_FORMAT)),
        (("9223372036854775807", 1, 19), Ok(("", i64::MAX))),
        (("9223372036854775808x", 20, 20), Err(OUT_OF_RANGE)),
      ],
      |(input, min, max)| number(input, min, max),
    )
    .map(drop)
  }

  #[test]
  fn offset_syntax_preserves_each_grammar() -> FieldTest<(OffsetSyntax, &'static str), i32> {
    check(
      [
        ((OffsetSyntax::Numeric, "-01: 30x"), Ok(("x", -5400))),
        ((OffsetSyntax::Numeric, "Z"), Err(INVALID)),
        ((OffsetSyntax::WithZulu, "zrest"), Ok(("rest", 0))),
        ((OffsetSyntax::WithZulu, "+01"), Err(TOO_SHORT)),
        ((OffsetSyntax::OptionalMinutes, "+01"), Ok(("", 3600))),
        ((OffsetSyntax::OptionalMinutes, "+011"), Err(TOO_SHORT)),
        ((OffsetSyntax::Rfc3339, "\u{2212}01:15"), Ok(("", -4500))),
        ((OffsetSyntax::Rfc3339, "+0100"), Err(INVALID)),
        ((OffsetSyntax::Rfc3339, "+01:60"), Err(OUT_OF_RANGE)),
        ((OffsetSyntax::Numeric, "+\u{e9}00"), Err(INVALID)),
        ((OffsetSyntax::Numeric, ""), Err(TOO_SHORT)),
      ],
      |(syntax, input)| syntax.scan(input),
    )
    .map(drop)
  }
}
