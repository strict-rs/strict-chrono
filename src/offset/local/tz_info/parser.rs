use std::ffi::CStr;
use std::io;
use std::io::ErrorKind;
use std::iter;
use std::num::ParseIntError;
use std::str;
use std::str::FromStr;

use super::ZoneError;
use super::rule::TransitionRule;
use super::timezone::LeapSecond;
use super::timezone::LocalTimeType;
use super::timezone::TimeZone;
use super::timezone::Transition;

/// Decode one complete `TZif` file, including its version-specific blocks and optional footer.
#[allow(
  clippy::single_call_fn,
  reason = "keeps binary TZif decoding and footer validation separate from ownership and lookup of the decoded rules"
)]
pub(super) fn parse(bytes: &[u8]) -> Result<TimeZone, ZoneError> {
  let mut cursor = Cursor::new(bytes);
  let first = State::new(&mut cursor, TimeWidth::Seconds32)?;
  let (state, footer) = match first.header.version {
    Version::V1 => {
      if cursor.is_empty() {
        (first, None)
      } else {
        return Err(ZoneError::InvalidTzFile("remaining data after end of TZif v1 data block"));
      }
    }
    Version::V2 | Version::V3 => {
      let extended = State::new(&mut cursor, TimeWidth::Seconds64)?;
      (extended, Some(cursor.remaining))
    }
  };

  let mut times = Cursor::new(state.transition_times);
  let transitions = state
    .transition_types
    .iter()
    .map(|index| Ok::<_, ZoneError>(Transition::new(state.time_width.read(&mut times)?, usize::from(*index))))
    .collect::<Result<_, _>>()?;

  let local_time_types = state
    .local_time_types
    .as_chunks::<6>()
    .0
    .iter()
    .map(|&[offset @ .., daylight, name_index]| {
      let is_dst = match daylight {
        0 => false,
        1 => true,
        _ => return Err(ZoneError::InvalidTzFile("invalid DST indicator")),
      };
      let name = state
        .names
        .get(usize::from(name_index)..)
        .and_then(|suffix| CStr::from_bytes_until_nul(suffix).ok())
        .ok_or(ZoneError::InvalidTzFile("invalid time zone name char index"))?
        .to_bytes();
      LocalTimeType::new(i32::from_be_bytes(offset), is_dst, (!name.is_empty()).then_some(name))
    })
    .collect::<Result<_, _>>()?;

  let mut leap_records = Cursor::new(state.leap_seconds);
  let leap_seconds = (0..state.header.leap_count)
    .map(|_| {
      let instant = state.time_width.read(&mut leap_records)?;
      Ok::<_, ZoneError>(LeapSecond::new(instant, i32::from_be_bytes(leap_records.word()?)))
    })
    .collect::<Result<_, _>>()?;

  let std_walls_iter = state.std_walls.iter().copied().chain(iter::repeat(0));
  let ut_locals_iter = state.ut_locals.iter().copied().chain(iter::repeat(0));
  if std_walls_iter
    .zip(ut_locals_iter)
    .take(state.header.type_count)
    .any(|pair| !matches!(pair, (0 | 1, 0) | (1, 1)))
  {
    return Err(ZoneError::InvalidTzFile("invalid couple of standard/wall and UT/local indicators"));
  }

  let extra_rule = match footer {
    Some(suffix) => {
      let text = str::from_utf8(suffix)?;
      let body = text
        .strip_prefix('\n')
        .and_then(|rest| rest.strip_suffix('\n'))
        .filter(|rule| !rule.contains('\n'))
        .ok_or(ZoneError::InvalidTzFile("invalid footer"))?;
      let tz_string = body.trim_ascii();
      if tz_string.starts_with(':') || tz_string.contains('\0') {
        return Err(ZoneError::InvalidTzFile("invalid footer"));
      }

      if tz_string.is_empty() {
        None
      } else {
        Some(TransitionRule::from_tz_string(
          tz_string.as_bytes(),
          state.header.version == Version::V3,
        )?)
      }
    }
    None => None,
  };

  TimeZone::new(transitions, local_time_types, leap_seconds, extra_rule.as_ref())
}

/// `TZif` data blocks
struct State<'a> {
  /// Counts and version that describe this data block.
  header:           Header,
  /// Encoding used by transition times and leap-second instants.
  time_width:       TimeWidth,
  /// Transition times data block
  transition_times: &'a [u8],
  /// Transition types data block
  transition_types: &'a [u8],
  /// Local time types data block
  local_time_types: &'a [u8],
  /// Time zone names data block
  names:            &'a [u8],
  /// Leap seconds data block
  leap_seconds:     &'a [u8],
  /// Standard/wall indicators data block
  std_walls:        &'a [u8],
  /// UT/local indicators data block
  ut_locals:        &'a [u8],
}

impl<'a> State<'a> {
  /// Read `TZif` data blocks
  fn new(cursor: &mut Cursor<'a>, time_width: TimeWidth) -> Result<Self, ZoneError> {
    let header = Header::new(cursor)?;
    let (timestamp_bytes, leap_bytes) = match time_width {
      TimeWidth::Seconds32 => (4, 8),
      TimeWidth::Seconds64 => (8, 12),
    };

    Ok(Self {
      time_width,
      transition_times: cursor.records(header.transition_count, timestamp_bytes)?,
      transition_types: cursor.read_exact(header.transition_count)?,
      local_time_types: cursor.records(header.type_count, 6)?,
      names: cursor.read_exact(header.char_count)?,
      leap_seconds: cursor.records(header.leap_count, leap_bytes)?,
      std_walls: cursor.read_exact(header.std_wall_count)?,
      ut_locals: cursor.read_exact(header.ut_local_count)?,
      header,
    })
  }
}

/// Signed timestamps occupy four bytes in the first block and eight in the extended block.
#[derive(Clone, Copy)]
enum TimeWidth {
  /// Signed 32-bit seconds.
  Seconds32,
  /// Signed 64-bit seconds.
  Seconds64,
}

impl TimeWidth {
  /// Read one signed big-endian instant without advancing past a truncated field.
  fn read(self, cursor: &mut Cursor<'_>) -> io::Result<i64> {
    match self {
      Self::Seconds32 => Ok(i64::from(i32::from_be_bytes(cursor.word()?))),
      Self::Seconds64 => Ok(i64::from_be_bytes(cursor.word()?)),
    }
  }
}

/// `TZif` header
#[derive(Debug)]
struct Header {
  /// `TZif` version
  version:          Version,
  /// Number of UT/local indicators
  ut_local_count:   usize,
  /// Number of standard/wall indicators
  std_wall_count:   usize,
  /// Number of leap-second records
  leap_count:       usize,
  /// Number of transition times
  transition_count: usize,
  /// Number of local time type records
  type_count:       usize,
  /// Number of time zone names bytes
  char_count:       usize,
}

impl Header {
  /// Read a `TZif` header and validate the relationships between its section counts.
  #[allow(
    clippy::single_call_fn,
    reason = "validates TZif section counts before the block reader uses them to slice the binary input"
  )]
  fn new(cursor: &mut Cursor<'_>) -> Result<Self, ZoneError> {
    let magic = cursor.read_exact(4)?;
    if magic != *b"TZif" {
      return Err(ZoneError::InvalidTzFile("invalid magic number"));
    }

    let version = match cursor.word()? {
      [0x00] => Version::V1,
      [0x32] => Version::V2,
      [0x33] => Version::V3,
      _ => return Err(ZoneError::UnsupportedTzFile("unsupported TZif version")),
    };

    cursor.skip(15)?;
    let mut count = || {
      let count = u32::from_be_bytes(cursor.word()?);
      usize::try_from(count).map_err(|source| ZoneError::SectionCount {
        count,
        source,
      })
    };
    let ut_local_count = count()?;
    let std_wall_count = count()?;
    let leap_count = count()?;
    let transition_count = count()?;
    let type_count = count()?;
    let char_count = count()?;

    if !(type_count != 0
      && char_count != 0
      && (ut_local_count == 0 || ut_local_count == type_count)
      && (std_wall_count == 0 || std_wall_count == type_count))
    {
      return Err(ZoneError::InvalidTzFile("invalid header"));
    }

    Ok(Self {
      version,
      ut_local_count,
      std_wall_count,
      leap_count,
      transition_count,
      type_count,
      char_count,
    })
  }
}

/// The unread suffix of a binary timezone file or POSIX rule string.
#[derive(Debug, Eq, PartialEq)]
pub(super) struct Cursor<'a> {
  /// Slice representing the remaining data to be read
  remaining: &'a [u8],
}

impl<'a> Cursor<'a> {
  /// Construct a new `Cursor` from remaining data
  pub(super) const fn new(remaining: &'a [u8]) -> Self {
    Self {
      remaining,
    }
  }

  /// Inspect the next byte without consuming it.
  pub(super) const fn peek(&self) -> Option<&u8> {
    self.remaining.first()
  }

  /// Return whether the cursor has consumed the entire input.
  pub(super) const fn is_empty(&self) -> bool {
    self.remaining.is_empty()
  }

  /// Consume a complete fixed-size field, leaving the cursor in place on truncation.
  fn word<const SIZE: usize>(&mut self) -> io::Result<[u8; SIZE]> {
    let (field, rest) = self.remaining.split_first_chunk::<SIZE>().ok_or(ErrorKind::UnexpectedEof)?;
    self.remaining = rest;
    Ok(*field)
  }

  /// Read the section only when its declared record count fits the address space and the input.
  fn records(&mut self, count: usize, width: usize) -> io::Result<&'a [u8]> {
    self.read_exact(count.checked_mul(width).ok_or(ErrorKind::UnexpectedEof)?)
  }

  /// Consume exactly `count` bytes or leave the entire input available on truncation.
  fn read_exact(&mut self, count: usize) -> io::Result<&'a [u8]> {
    self.remaining.split_off(..count).ok_or_else(|| ErrorKind::UnexpectedEof.into())
  }

  /// Advance over exactly `count` bytes, rejecting a truncated field.
  pub(super) fn skip(&mut self, count: usize) -> io::Result<()> {
    self.read_exact(count).map(drop)
  }

  /// Read bytes and compare them to the provided tag.
  pub(super) fn read_tag(&mut self, tag: &[u8]) -> io::Result<()> {
    if self.read_exact(tag.len())? == tag {
      Ok(())
    } else {
      Err(io::Error::from(ErrorKind::InvalidData))
    }
  }

  /// Read bytes if the remaining data is prefixed by the provided tag
  pub(super) fn read_optional_tag(&mut self, tag: &[u8]) -> bool {
    let Some(rest) = self.remaining.strip_prefix(tag) else {
      return false;
    };
    self.remaining = rest;
    true
  }

  /// Read a decimal integer through its last ASCII digit.
  pub(super) fn read_int<T: FromStr<Err = ParseIntError>>(&mut self) -> Result<T, ZoneError> {
    let bytes = self.read_until(|byte| !byte.is_ascii_digit())?;
    Ok(str::from_utf8(bytes)?.parse()?)
  }

  /// Read bytes until the provided predicate is true
  pub(super) fn read_until(&mut self, stop: impl Fn(&u8) -> bool) -> io::Result<&'a [u8]> {
    let length = self.remaining.iter().position(stop).unwrap_or(self.remaining.len());
    self.read_exact(length)
  }
}

/// `TZif` version
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum Version {
  /// Version 1
  V1,
  /// Version 2
  V2,
  /// Version 3
  V3,
}

#[cfg(test)]
mod tests {
  use std::io;
  use std::io::ErrorKind;

  use strict_test_support::ensure_that;

  use super::Cursor;
  use super::LocalTimeType;
  use super::TimeZone;
  use super::ZoneError;
  use super::parse;

  /// Encode the signature, version, and six section counts of a `TZif` header.
  fn zone_header(version: u8, counts: &[u32; 6]) -> Vec<u8> {
    let mut file = Vec::from(*b"TZif");
    file.push(version);
    file.extend([0; 15]);
    file.extend(counts.iter().copied().flat_map(u32::to_be_bytes));
    file
  }

  /// Encode one fixed-offset type with independent daylight, designation and indicator fields.
  fn fixed_zone(version: u8, daylight: u8, name_index: u8, names: [u8; 4], indicators: [u8; 2]) -> Vec<u8> {
    let mut file = zone_header(version, &[1, 1, 0, 0, 1, 4]);
    file.extend(3600_i32.to_be_bytes());
    file.extend([daylight, name_index]);
    file.extend(names);
    file.extend(indicators);
    file
  }

  /// The decoded zone and the invalid field expected for malformed records.
  type Record = (Result<TimeZone, ZoneError>, Option<&'static str>);

  /// Native parser results for an exact v1 record and three invalid file boundaries.
  type FileBoundaries = [Result<TimeZone, ZoneError>; 4];

  #[test]
  fn validates_tzif_version_counts_and_the_end_of_a_v1_file() -> crate::PredicateTest<FileBoundaries> {
    let valid = fixed_zone(0, 0, 0, *b"CET\0", [0, 0]);
    let mut trailing = valid.clone();
    trailing.push(0);
    let unsupported = fixed_zone(b'9', 0, 0, *b"CET\0", [0, 0]);
    let inconsistent = zone_header(0, &[2, 1, 0, 0, 1, 4]);
    ensure_that(
      [parse(&valid), parse(&trailing), parse(&unsupported), parse(&inconsistent)],
      "a v1 block must end at EOF, and format versions and indicator counts are validated before reading data",
      |files| {
        let [complete, extra, version, counts] = files.each_ref();
        complete
          .as_ref()
          .is_ok_and(|zone| zone.find_local_time_type(0).is_ok_and(|kind| kind.offset() == 3600))
          && matches!(
            *extra,
            Err(ZoneError::InvalidTzFile("remaining data after end of TZif v1 data block"))
          )
          && matches!(*version, Err(ZoneError::UnsupportedTzFile("unsupported TZif version")))
          && matches!(*counts, Err(ZoneError::InvalidTzFile("invalid header")))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Offsets observed through one decoded `TZif` block, retaining parse and lookup errors.
  type TransitionReadings = Result<[Result<LocalTimeType, ZoneError>; 3], ZoneError>;

  #[test]
  fn extended_tzif_switches_offsets_at_a_transition_after_2038() -> crate::PredicateTest<TransitionReadings> {
    let cutover = 2_200_000_000_i64;
    let mut bytes = fixed_zone(b'2', 0, 0, *b"CET\0", [0, 0]);
    bytes.extend(zone_header(b'2', &[0, 0, 0, 1, 2, 9]));
    bytes.extend(cutover.to_be_bytes());
    bytes.push(1);
    bytes.extend(3600_i32.to_be_bytes());
    bytes.extend([0, 0]);
    bytes.extend(7200_i32.to_be_bytes());
    bytes.extend([1, 4]);
    bytes.extend(*b"CET\0CEST\0");
    bytes.extend(*b"\n\n");

    let readings =
      parse(&bytes).map(|zone| [2_199_999_999, cutover, 2_200_000_001].map(|instant| zone.find_local_time_type(instant).copied()));
    ensure_that(
      readings,
      "the extended transition uses all eight timestamp bytes and applies the new offset starting at the cutover",
      |decoded| {
        decoded.as_ref().is_ok_and(|offsets| {
          offsets
            .iter()
            .zip([3600, 7200, 7200])
            .all(|(offset, expected)| offset.as_ref().is_ok_and(|actual| actual.offset() == expected))
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn validates_type_designations_and_time_indicators() -> crate::PredicateTest<[Record; 7]> {
    let cases = [
      (0, 0, b"CET\0", [0, 0], None),
      (1, 0, b"CET\0", [1, 1], None),
      (2, 0, b"CET\0", [0, 0], Some("invalid DST indicator")),
      (0, 4, b"CET\0", [0, 0], Some("invalid time zone name char index")),
      (0, 0, b"ABCD", [0, 0], Some("invalid time zone name char index")),
      (
        0,
        0,
        b"CET\0",
        [0, 1],
        Some("invalid couple of standard/wall and UT/local indicators"),
      ),
      (
        0,
        0,
        b"CET\0",
        [2, 0],
        Some("invalid couple of standard/wall and UT/local indicators"),
      ),
    ]
    .map(|(dst, index, names, indicators, expected)| (parse(&fixed_zone(0, dst, index, *names, indicators)), expected));
    ensure_that(
      cases,
      "valid fixed offsets decode and each malformed record reports its offending field",
      |records| {
        records.iter().all(|&(ref result, expected)| match (result.as_ref(), expected) {
          (Ok(zone), None) => zone.find_local_time_type(0).is_ok_and(|kind| kind.offset() == 3600),
          (Err(&ZoneError::InvalidTzFile(actual)), Some(reason)) => actual == reason,
          _ => false,
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// File version, complete encoded blocks, expected offset, and the original decoding result.
  type FooterSample = (u8, Vec<u8>, Option<i32>, Result<TimeZone, ZoneError>);

  #[test]
  fn extended_blocks_require_both_footer_delimiters() -> crate::PredicateTest<[[FooterSample; 8]; 2]> {
    let footers = [
      (b"\n\n".as_slice(), Some(3600)),
      (b"\nUTC0\n", Some(0)),
      (b"\n", None),
      (b"\nUTC0", None),
      (b"UTC0\n", None),
      (b"\nUTC0\n\n", None),
      (b"\n:UTC\n", None),
      (b"\nUTC\0\n", None),
    ];
    let read = |version, (footer, expected): (&[u8], Option<i32>)| {
      let block = fixed_zone(version, 0, 0, *b"CET\0", [0, 0]);
      let file = [block.as_slice(), block.as_slice(), footer].concat();
      let decoded = parse(&file);
      (version, file, expected, decoded)
    };
    let cases = b"23".map(|version| footers.map(|footer| read(version, footer)));
    ensure_that(
      cases,
      "TZif v2 and v3 distinguish an empty rule from a truncated or malformed footer",
      |versions| {
        versions
          .iter()
          .flatten()
          .all(|&(_, _, expected, ref decoded)| match (expected, decoded.as_ref()) {
            (Some(offset), Ok(zone)) => zone.find_local_time_type(0).is_ok_and(|kind| kind.offset() == offset),
            (None, Err(&ZoneError::InvalidTzFile("invalid footer"))) => true,
            _ => false,
          })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Both unsuccessful section reads and the resulting file signature read.
  type CursorReadings = (io::Result<&'static [u8]>, io::Result<&'static [u8]>, io::Result<[u8; 4]>);

  #[test]
  fn incomplete_sections_preserve_the_unread_bytes() -> crate::PredicateTest<CursorReadings> {
    let mut cursor = Cursor::new(b"TZif");
    let overflow = cursor.records(usize::MAX, 8);
    let truncated = cursor.records(2, 4);
    let remaining = cursor.word();
    ensure_that(
      (overflow, truncated, remaining),
      "truncated and unaddressable record sections leave the signature available",
      |outcomes| {
        [&outcomes.0, &outcomes.1]
          .iter()
          .all(|result| result.as_ref().is_err_and(|error| error.kind() == ErrorKind::UnexpectedEof))
          && outcomes.2.as_ref().is_ok_and(|magic| magic == b"TZif")
      },
    )
    .map(drop)
    .map_err(Box::new)
  }
}
