#![deny(missing_docs)]
#![warn(unreachable_pub)]

use std::io;
use std::num::ParseIntError;
use std::num::TryFromIntError;
use std::str::Utf8Error;

mod timezone;
pub(super) use timezone::TimeZone;

/// Decode timezone files into transition tables and an optional POSIX footer.
mod parser;
/// Interpret fixed and annually recurring timezone rules.
mod rule;

/// A failure reading timezone data, interpreting a rule, or resolving a local time.
#[derive(Debug, thiserror::Error)]
pub(super) enum ZoneError {
  /// Local time type search error
  #[error("{0}")]
  FindLocalTimeType(&'static str),
  /// Three distinct UTC instants matched a wall time which cannot fit in a two-way fold.
  #[error("local time {local} has at least three matching offsets {offsets:?}")]
  OverlappingLocalTimes {
    /// Wall-clock reading shared by the candidate instants.
    local:   crate::NaiveDateTime,
    /// Signed seconds east of UTC in order of the candidate instants, earliest first.
    offsets: [i32; 3],
  },
  /// Local time type error
  #[error("invalid local time type: {0}")]
  LocalTimeType(&'static str),
  /// Invalid `TZif` file
  #[error("{0}")]
  InvalidTzFile(&'static str),
  /// Invalid TZ string
  #[error("invalid TZ string: {0}")]
  InvalidTzString(&'static str),
  /// I/O error
  #[error(transparent)]
  Io(#[from] io::Error),
  /// Out of range error
  #[error("{0}")]
  OutOfRange(&'static str),
  /// A UTC second belongs to a year outside the range supported by annual transition rules.
  #[error("UTC year {year} exceeds the signed 32-bit rule range")]
  YearRange {
    /// Gregorian year corresponding to the requested UTC second.
    year:   i64,
    /// Integer conversion that could not represent this year.
    source: TryFromIntError,
  },
  /// Integer parsing error
  #[error(transparent)]
  ParseInt(#[from] ParseIntError),
  /// A section count cannot be represented by the reader's address space.
  #[error("timezone section count {count} exceeds the addressable size")]
  SectionCount {
    /// Count encoded in the file header.
    count:  u32,
    /// Failure to represent the count as a slice length.
    source: TryFromIntError,
  },
  /// Time zone error
  #[error("invalid time zone: {0}")]
  TimeZone(&'static str),
  /// Transition rule error
  #[error("invalid transition rule: {0}")]
  TransitionRule(&'static str),
  /// Unsupported `TZif` file
  #[error("{0}")]
  UnsupportedTzFile(&'static str),
  /// Unsupported TZ string
  #[error("unsupported TZ string: {0}")]
  UnsupportedTzString(&'static str),
  /// UTF-8 error
  #[error(transparent)]
  Utf8(#[from] Utf8Error),
}

impl ZoneError {
  /// Attribute a calendar range failure to the lookup that requested the instant.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps footer error attribution separate from selecting the active timezone rule"
  )]
  fn during_lookup(self) -> Self {
    if let Self::OutOfRange(detail) = self {
      Self::FindLocalTimeType(detail)
    } else {
      self
    }
  }
}

/// Number of hours in one day
const HOURS_PER_DAY: i64 = 24;
/// Number of seconds in one hour
const SECONDS_PER_HOUR: i64 = 3600;
/// Number of seconds in one day
const SECONDS_PER_DAY: i64 = SECONDS_PER_HOUR * HOURS_PER_DAY;
