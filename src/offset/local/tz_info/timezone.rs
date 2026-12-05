//! Types related to a time zone.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use super::SECONDS_PER_DAY;
use super::ZoneError;
use super::parser;
use super::rule::TransitionRule;
use crate::MappedLocalTime;
use crate::NaiveDateTime;

/// Time zone
#[derive(Debug, Clone, Eq, PartialEq)]
pub(in crate::offset::local) struct TimeZone {
  /// List of transitions
  transitions:      Vec<Transition>,
  /// List of local time types (cannot be empty)
  local_time_types: Vec<LocalTimeType>,
  /// List of leap seconds
  leap_seconds:     Vec<LeapSecond>,
  /// Extra transition rule applicable after the last transition
  extra_rule:       Option<TransitionRule>,
}

impl TimeZone {
  /// Read the configured timezone or the operating system's `/etc/localtime` rules.
  #[allow(
    clippy::single_call_fn,
    reason = "distinguishes an unset TZ environment, which uses the system timezone file, from an explicitly empty rule, which uses UTC"
  )]
  pub(in crate::offset::local) fn local(env_tz: Option<&str>) -> Result<Self, ZoneError> {
    Self::from_posix_tz(env_tz.unwrap_or("localtime"))
  }

  /// Construct a time zone from a POSIX TZ string, as described in [the POSIX documentation of the `TZ` environment variable](https://pubs.opengroup.org/onlinepubs/9699919799/basedefs/V1_chap08.html).
  #[allow(
    clippy::single_call_fn,
    reason = "owns the POSIX TZ selection order across the default path, named rule files and inline transition strings"
  )]
  fn from_posix_tz(tz_string: &str) -> Result<Self, ZoneError> {
    // It is commonly agreed (but not standard) that setting an empty `TZ=` uses UTC.
    if tz_string.is_empty() {
      return Ok(Self::utc());
    }

    if tz_string == "localtime" {
      return Self::from_tz_data(&fs::read("/etc/localtime")?);
    }

    // attributes are not allowed on if blocks in Rust 1.38
    #[cfg(any(target_os = "android", target_env = "ohos"))]
    {
      if let Ok(Some(bytes)) = crate::offset::local::tz_data::for_zone(tz_string) {
        return Self::from_tz_data(&bytes);
      }
    }

    let required_file = tz_string.strip_prefix(':');
    match read_tz_file(Path::new(required_file.unwrap_or(tz_string))) {
      Ok(bytes) => return Self::from_tz_data(&bytes),
      Err(error) if required_file.is_none() && missing_path(&error) => {}
      Err(error) => return Err(error.into()),
    }

    // TZ string extensions are not allowed
    let inline = tz_string.trim_matches(|character: char| character.is_ascii_whitespace());
    let rule = TransitionRule::from_tz_string(inline.as_bytes(), false)?;
    Self::new(vec![], rule.local_time_types().collect(), vec![], Some(&rule))
  }

  /// Construct a time zone
  pub(super) fn new(
    transitions: Vec<Transition>,
    local_time_types: Vec<LocalTimeType>,
    leap_seconds: Vec<LeapSecond>,
    extra_rule: Option<&TransitionRule>,
  ) -> Result<Self, ZoneError> {
    let new = Self {
      transitions,
      local_time_types,
      leap_seconds,
      extra_rule: extra_rule.copied(),
    };
    new.validate()?;
    Ok(new)
  }

  /// Construct a time zone from the contents of a time zone file
  ///
  /// Parse `TZif` data as described in [RFC 8536](https://datatracker.ietf.org/doc/html/rfc8536).
  pub(in crate::offset::local) fn from_tz_data(bytes: &[u8]) -> Result<Self, ZoneError> {
    parser::parse(bytes)
  }

  /// Construct the time zone associated to UTC
  pub(in crate::offset::local) fn utc() -> Self {
    Self {
      transitions:      Vec::new(),
      local_time_types: vec![LocalTimeType::UTC],
      leap_seconds:     Vec::new(),
      extra_rule:       None,
    }
  }

  /// Find the local time type associated to the time zone at the specified Unix time in seconds
  pub(in crate::offset::local) fn find_local_time_type(&self, unix_time: i64) -> Result<&LocalTimeType, ZoneError> {
    let count = if self.transitions.is_empty() {
      0
    } else {
      let corrected = self
        .unix_time_to_unix_leap_time(unix_time)
        .ok_or(ZoneError::FindLocalTimeType("out of range operation"))?;
      self
        .transitions
        .partition_point(|transition| transition.unix_leap_time <= corrected)
    };
    if count == self.transitions.len()
      && let Some(ref rule) = self.extra_rule
    {
      return rule.find_local_time_type(unix_time).map_err(ZoneError::during_lookup);
    }
    // RFC 8536 §3.2 uses a nonempty footer from the final transition onward and leaves that
    // interval unspecified without one. Keep the last recorded type in the latter case,
    // matching the behavior of older macOS TZif files that omit the footer.
    let latest = count.checked_sub(1).and_then(|index| self.transitions.get(index));
    self.type_at(latest.map_or(0, |transition| transition.local_time_type_index))
  }

  /// Resolve an index into the table shared by the transition history and its default type.
  fn type_at(&self, index: usize) -> Result<&LocalTimeType, ZoneError> {
    self
      .local_time_types
      .get(index)
      .ok_or(ZoneError::TimeZone("invalid local time type index"))
  }

  /// Invert the UTC lookup for each possible offset.
  ///
  /// Subtract a candidate offset from the wall time and resolve the resulting UTC instant. The
  /// candidate is valid only if that instant actually uses the same offset. This reuses the UTC
  /// lookup's leap corrections and footer rules. Checking every candidate also handles successive
  /// transitions whose folds overlap. For two valid offsets, the larger offset yields the earlier
  /// UTC instant because the offset is subtracted from the same wall time.
  pub(in crate::offset::local) fn find_local_time_type_from_local(
    &self,
    local_time: NaiveDateTime,
  ) -> Result<MappedLocalTime<LocalTimeType>, ZoneError> {
    let wall = local_time.and_utc().timestamp();
    let footer_types = self.extra_rule.iter().flat_map(TransitionRule::local_time_types);
    let mut mapping: MappedLocalTime<LocalTimeType> = MappedLocalTime::None;
    for candidate in self.local_time_types.iter().copied().chain(footer_types) {
      // A supported calendar second and a signed 32-bit offset fit together in i64.
      let instant = wall.saturating_sub(i64::from(candidate.ut_offset));
      let active = *self.find_local_time_type(instant)?;
      if active.ut_offset != candidate.ut_offset {
        continue;
      }
      mapping = match mapping {
        MappedLocalTime::None => MappedLocalTime::Single(active),
        MappedLocalTime::Single(known) if known.ut_offset > active.ut_offset => MappedLocalTime::Ambiguous(known, active),
        MappedLocalTime::Single(known) if known.ut_offset < active.ut_offset => MappedLocalTime::Ambiguous(active, known),
        MappedLocalTime::Ambiguous(first, last) if active != first && active != last => {
          let mut offsets = [first.offset(), last.offset(), active.offset()];
          offsets.sort_unstable_by(|left, right| right.cmp(left));
          return Err(ZoneError::OverlappingLocalTimes {
            local: local_time,
            offsets,
          });
        }
        known @ (MappedLocalTime::Single(_) | MappedLocalTime::Ambiguous(..)) => known,
      };
    }
    Ok(mapping)
  }

  /// Check time zone inputs
  fn validate(&self) -> Result<(), ZoneError> {
    // Check local time types
    if self.local_time_types.is_empty() {
      return Err(ZoneError::TimeZone("list of local time types must not be empty"));
    }

    // Check transitions
    let mut transitions = self.transitions.iter().peekable();
    while let Some(current) = transitions.next() {
      if current.local_time_type_index >= self.local_time_types.len() {
        return Err(ZoneError::TimeZone("invalid local time type index"));
      }

      if transitions
        .peek()
        .is_some_and(|next| current.unix_leap_time >= next.unix_leap_time)
      {
        return Err(ZoneError::TimeZone("invalid transition"));
      }
    }

    // Check leap seconds
    if self
      .leap_seconds
      .first()
      .is_some_and(|first| first.unix_leap_time < 0 || first.correction.unsigned_abs() != 1)
    {
      return Err(ZoneError::TimeZone("invalid leap second"));
    }

    let min_interval = SECONDS_PER_28_DAYS - 1;

    for &[first, second] in self.leap_seconds.array_windows() {
      if second.unix_leap_time.saturating_sub(first.unix_leap_time) < min_interval || second.correction.abs_diff(first.correction) != 1 {
        return Err(ZoneError::TimeZone("invalid leap second"));
      }
    }

    // Check extra rule
    let Some((extra_rule, last_transition)) = self.extra_rule.as_ref().zip(self.transitions.last()) else {
      return Ok(());
    };
    let last_local_time_type = self.type_at(last_transition.local_time_type_index)?;
    let unix_time = self
      .unix_leap_time_to_unix_time(last_transition.unix_leap_time)
      .ok_or(ZoneError::TimeZone("out of range operation"))?;

    let rule_local_time_type = match extra_rule.find_local_time_type(unix_time) {
      Ok(rule_local_time_type) => rule_local_time_type,
      Err(ZoneError::OutOfRange(error)) => return Err(ZoneError::TimeZone(error)),
      Err(err) => return Err(err),
    };

    if last_local_time_type != rule_local_time_type {
      return Err(ZoneError::TimeZone(
        "extra transition rule is inconsistent with the last transition",
      ));
    }

    Ok(())
  }

  /// Convert Unix time to Unix leap time, from the list of leap seconds in a time zone
  fn unix_time_to_unix_leap_time(&self, unix_time: i64) -> Option<i64> {
    let mut corrected = unix_time;
    for leap in &self.leap_seconds {
      if corrected < leap.unix_leap_time {
        break;
      }
      corrected = unix_time.checked_add(i64::from(leap.correction))?;
    }
    Some(corrected)
  }

  /// Convert Unix leap time to Unix time, from the list of leap seconds in a time zone
  fn unix_leap_time_to_unix_time(&self, unix_leap_time: i64) -> Option<i64> {
    if unix_leap_time == i64::MIN {
      return None;
    }
    let earlier = self.leap_seconds.partition_point(|leap| leap.unix_leap_time < unix_leap_time);
    let correction = earlier
      .checked_sub(1)
      .and_then(|index| self.leap_seconds.get(index))
      .map_or(0, |leap| leap.correction);
    unix_leap_time.checked_sub(i64::from(correction))
  }
}

/// Transition of a `TZif` file
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(super) struct Transition {
  /// Unix leap time
  unix_leap_time:        i64,
  /// Index specifying the local time type of the transition
  local_time_type_index: usize,
}

impl Transition {
  /// Construct a `TZif` file transition
  #[allow(
    clippy::single_call_fn,
    reason = "lets the TZif reader construct transition records while keeping the stored fields private to timezone lookup"
  )]
  pub(super) const fn new(unix_leap_time: i64, local_time_type_index: usize) -> Self {
    Self {
      unix_leap_time,
      local_time_type_index,
    }
  }
}

/// Leap second of a `TZif` file
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(super) struct LeapSecond {
  /// Unix leap time
  unix_leap_time: i64,
  /// Leap second correction
  correction:     i32,
}

impl LeapSecond {
  /// Construct a `TZif` file leap second
  #[allow(
    clippy::single_call_fn,
    reason = "lets the TZif reader construct leap-second records while keeping time correction fields private to timezone lookup"
  )]
  pub(super) const fn new(unix_leap_time: i64, correction: i32) -> Self {
    Self {
      unix_leap_time,
      correction,
    }
  }
}

/// ASCII-encoded fixed-capacity string, used for storing time zone names
#[derive(Copy, Clone, Eq, PartialEq)]
struct TimeZoneName {
  /// Designation padded with spaces, which the input alphabet excludes.
  bytes: [u8; 31],
}

impl TimeZoneName {
  /// Construct a time zone name
  ///
  /// man tzfile(5):
  /// Time zone designations should consist of at least three (3) and no more than six (6) ASCII
  /// characters from the set of alphanumerics, “-”, and “+”. This is for compatibility with
  /// POSIX requirements for time zone abbreviations.
  ///
  /// That is a *should*, not a *must*: `zic` and glibc accept longer
  /// designations and a slightly wider character set (notably `_`). Rejecting
  /// an over-long designation would fail the whole `TZif` parse and make `Local`
  /// fall back to UTC, so we keep the offset and simply truncate the name to
  /// the 31-byte buffer, and additionally allow `_`.
  #[allow(
    clippy::single_call_fn,
    reason = "owns the compatibility and truncation rules for the fixed-capacity timezone name representation"
  )]
  fn new(input: &[u8]) -> Result<Self, ZoneError> {
    if input.len() < 3 {
      return Err(ZoneError::LocalTimeType("time zone name must have at least 3 characters"));
    }

    let mut bytes = [b' '; 31];
    for (slot, &byte) in bytes.iter_mut().zip(input) {
      if !byte.is_ascii_alphanumeric() && !matches!(byte, b'+' | b'-' | b'_') {
        return Err(ZoneError::LocalTimeType("invalid characters in time zone name"));
      }
      *slot = byte;
    }

    Ok(Self {
      bytes,
    })
  }

  /// Returns time zone name as a byte slice
  const fn as_bytes(&self) -> &[u8] {
    self.bytes.trim_ascii_end()
  }
}

impl fmt::Debug for TimeZoneName {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "\"{}\"", self.as_bytes().escape_ascii())
  }
}

/// Local time type associated to a time zone
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(in crate::offset::local) struct LocalTimeType {
  /// Offset from UTC in seconds
  pub(super) ut_offset: i32,
  /// Daylight Saving Time indicator
  is_dst:               bool,
  /// Time zone name
  name:                 Option<TimeZoneName>,
}

impl LocalTimeType {
  /// Construct a local time type
  pub(super) fn new(ut_offset: i32, is_dst: bool, name: Option<&[u8]>) -> Result<Self, ZoneError> {
    if ut_offset == i32::MIN {
      return Err(ZoneError::LocalTimeType("invalid UTC offset"));
    }

    Ok(Self {
      ut_offset,
      is_dst,
      name: name.map(TimeZoneName::new).transpose()?,
    })
  }

  /// Returns offset from UTC in seconds
  pub(crate) const fn offset(&self) -> i32 {
    self.ut_offset
  }

  /// Zero local offset used by the UTC timezone.
  pub(super) const UTC: Self = Self {
    ut_offset: 0,
    is_dst:    false,
    name:      None,
  };
}

/// A missing component permits another timezone directory or an inline POSIX rule.
fn missing_path(error: &io::Error) -> bool {
  matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

/// Read the first available timezone file, retaining an I/O failure if no candidate succeeds.
#[allow(
  clippy::single_call_fn,
  reason = "retains meaningful directory lookup errors and keeps that search policy separate from inline TZ parsing"
)]
fn read_tz_file(path: &Path) -> io::Result<Vec<u8>> {
  #[cfg(unix)]
  if path.is_relative() {
    let mut failure = None;
    for folder in ZONE_INFO_DIRECTORIES {
      match fs::read(Path::new(folder).join(path)) {
        Ok(bytes) => return Ok(bytes),
        Err(error) if failure.is_none() && !missing_path(&error) => failure = Some(error),
        Err(_) => {}
      }
    }
    return Err(failure.unwrap_or_else(|| io::ErrorKind::NotFound.into()));
  }
  fs::read(path)
}

/// System directories searched for named `TZif` files.
#[cfg(unix)]
const ZONE_INFO_DIRECTORIES: [&str; 4] = [
  "/usr/share/zoneinfo", "/share/zoneinfo", "/etc/zoneinfo", "/usr/share/lib/zoneinfo",
];

/// Number of seconds in 28 days
const SECONDS_PER_28_DAYS: i64 = SECONDS_PER_DAY * 28;

#[cfg(test)]
mod tests {
  use std::env;
  use std::fs;
  use std::io;

  use super::super::ZoneError;
  use super::LeapSecond;
  use super::LocalTimeType;
  use super::TimeZone;
  use super::TimeZoneName;
  use super::Transition;
  use super::TransitionRule;

  /// A timezone operation with its original rule, lookup, or validation failure.
  type ZoneResult<Value> = Result<Value, ZoneError>;

  /// A wall-clock second, its expected offsets in UTC order, and its actual lookup.
  type WallReading = (
    i64,
    crate::MappedLocalTime<i32>,
    Option<Result<crate::MappedLocalTime<LocalTimeType>, ZoneError>>,
  );

  /// Transition table construction and its observed gap and fold boundaries.
  type WallCases = (ZoneResult<TimeZone>, Vec<WallReading>);

  #[test]
  fn wall_times_respect_both_edges_of_gaps_and_folds() -> crate::PredicateTest<Vec<WallCases>> {
    use crate::LocalResult::Ambiguous;
    use crate::LocalResult::None as Gap;
    use crate::LocalResult::Single;

    let table = |correction: i64, leaps| {
      let summer = LocalTimeType::new(3600, true, Some(b"DST"))?;
      TimeZone::new(
        vec![
          Transition::new(86_400_i64.saturating_add(correction), 1),
          Transition::new(259_200_i64.saturating_add(correction), 0),
        ],
        vec![LocalTimeType::UTC, summer],
        leaps,
        None,
      )
    };
    // The POSIX rule changes at the same two UTC instants as the historical tables.
    let zones = [
      table(0, vec![]),
      table(1, vec![LeapSecond::new(0, 1)]),
      TimeZone::from_posix_tz("STD0DST-1,1/0,3/1"),
    ];
    let observations = zones
      .into_iter()
      .map(|zone| {
        let samples = [
          (86_399, Single(0)),
          (86_400, Gap),
          (89_999, Gap),
          (90_000, Single(3600)),
          (259_199, Single(3600)),
          (259_200, Ambiguous(3600, 0)),
          (262_799, Ambiguous(3600, 0)),
          (262_800, Single(0)),
        ];
        let readings = samples
          .into_iter()
          .map(|(second, expected)| {
            let wall = crate::DateTime::from_timestamp_secs(second);
            let offsets = wall
              .zip(zone.as_ref().ok())
              .map(|(clock, rules)| rules.find_local_time_type_from_local(clock.naive_utc()));
            (second, expected, offsets)
          })
          .collect();
        (zone, readings)
      })
      .collect();
    let agrees = |&(_, expected, ref lookup): &WallReading| {
      let Some(Ok(ref result)) = *lookup else { return false };
      result.map(|kind| kind.offset()) == expected
    };
    strict_test_support::ensure_that(
      observations,
      "local offsets map back to real UTC instants, earliest first",
      |rows: &Vec<WallCases>| rows.iter().all(|sample| sample.0.is_ok() && sample.1.iter().all(agrees)),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// A decoded POSIX zone and the independently constructed fixed local time type.
  type FixedRuleCase = (ZoneResult<TransitionRule>, ZoneResult<LocalTimeType>);

  #[test]
  fn test_no_dst() -> crate::PredicateTest<FixedRuleCase> {
    let rule = TransitionRule::from_tz_string(b"HST10", false);
    let expected = LocalTimeType::new(-36_000, false, Some(b"HST"));
    strict_test_support::ensure_that(
      (rule, expected),
      "HST10 is a fixed offset ten hours west of UTC",
      |readings| matches!(readings,(Ok(TransitionRule::Fixed(actual)),Ok(wanted)) if actual == wanted),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Result of mapping one local calendar reading to its active local time types.
  type LocalMapping = ZoneResult<crate::MappedLocalTime<LocalTimeType>>;

  /// The renamed local time type and the result of resolving the first wall time under it.
  type RenamedZone = (LocalTimeType, LocalMapping);

  #[test]
  fn name_changes_without_a_clock_shift_are_unique() -> crate::PredicateTest<ZoneResult<RenamedZone>> {
    let observed = (|| {
      let renamed = LocalTimeType::new(0, false, Some(b"NEW"))?;
      let zone = TimeZone::new(vec![Transition::new(0, 1)], vec![LocalTimeType::UTC, renamed], vec![], None)?;
      Ok((
        renamed,
        zone.find_local_time_type_from_local(crate::DateTime::UNIX_EPOCH.naive_utc()),
      ))
    })();
    strict_test_support::ensure_that(
      observed,
      "the single instant uses the designation in force at the transition",
      |result| matches!(result, Ok((expected, Ok(crate::MappedLocalTime::Single(active)))) if active == expected),
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn reports_three_distinct_matches_in_overlapping_folds() -> crate::PredicateTest<ZoneResult<Option<LocalMapping>>> {
    let observed = (|| {
      let offsets = vec![
        LocalTimeType::new(7200, false, None)?,
        LocalTimeType::new(3600, false, None)?,
        LocalTimeType::UTC,
      ];
      let zone = TimeZone::new(vec![Transition::new(0, 1), Transition::new(1800, 2)], offsets, vec![], None)?;
      Ok(crate::DateTime::from_timestamp_secs(4500).map(|clock| zone.find_local_time_type_from_local(clock.naive_utc())))
    })();
    strict_test_support::ensure_that(observed, "all three real candidate offsets accompany the overlapping-fold failure", |result| {
      matches!(result, Ok(Some(Err(ZoneError::OverlappingLocalTimes { local, offsets }))) if local.and_utc().timestamp() == 4500 && *offsets == [7200, 3600, 0])
    }).map(drop).map_err(Box::new)
  }

  #[test]
  fn test_error() -> crate::PredicateTest<[Result<TransitionRule, ZoneError>; 2]> {
    let rules = [b"IST-1GMT0".as_slice(), b"EET-2EEST".as_slice()].map(|source| TransitionRule::from_tz_string(source, false));
    strict_test_support::ensure_that(rules, "a daylight designation without transitions is unsupported", |samples| {
      samples
        .iter()
        .all(|rule| matches!(rule, Err(ZoneError::UnsupportedTzString(_))))
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// UTC leap-second table encoded in the reference `TZif` file.
  fn recorded_leaps() -> Vec<LeapSecond> {
    [
      78_796_800, 94_694_401, 126_230_402, 157_766_403, 189_302_404, 220_924_805, 252_460_806, 283_996_807, 315_532_808, 362_793_609,
      394_329_610, 425_865_611, 489_024_012, 567_993_613, 631_152_014, 662_688_015, 709_948_816, 741_484_817, 773_020_818, 820_454_419,
      867_715_220, 915_148_821, 1_136_073_622, 1_230_768_023, 1_341_100_824, 1_435_708_825, 1_483_228_826,
    ]
    .into_iter()
    .zip(1_i32..)
    .map(|(instant, correction)| LeapSecond::new(instant, correction))
    .collect()
  }

  /// Requested Unix timestamp, expected local time type, and actual lookup.
  type FixtureSample = (i64, ZoneResult<LocalTimeType>, Option<ZoneResult<LocalTimeType>>);

  /// Decoded binary rules and the independently expected records and UTC samples.
  #[derive(Debug)]
  struct ZoneFixture {
    /// Rules obtained from the fixture bytes.
    decoded:  Result<TimeZone, ZoneError>,
    /// Expected table, names, leap seconds and POSIX footer.
    expected: Result<TimeZone, ZoneError>,
    /// Requested Unix timestamps, expected local types and actual lookups.
    samples:  Vec<FixtureSample>,
  }
  /// All rule and lookup evidence at a binary fixture mismatch.
  type ZoneFixtureError = Box<strict_test_support::PredicateFailure<ZoneFixture>>;

  /// Compare the decoded records and offset at each requested instant.
  fn check_zone_fixture(
    bytes: &[u8],
    expected: Result<TimeZone, ZoneError>,
    probes: impl IntoIterator<Item = (i64, Result<LocalTimeType, ZoneError>)>,
  ) -> Result<ZoneFixture, ZoneFixtureError> {
    let decoded = TimeZone::from_tz_data(bytes);
    let samples = probes
      .into_iter()
      .map(|(instant, kind)| {
        (
          instant,
          kind,
          decoded.as_ref().ok().map(|rules| rules.find_local_time_type(instant).copied()),
        )
      })
      .collect();
    strict_test_support::ensure_that(
      ZoneFixture {
        decoded,
        expected,
        samples,
      },
      "TZif records and UTC lookups agree with the reference zone",
      |fixture| {
        matches!((fixture.decoded.as_ref(), fixture.expected.as_ref()), (Ok(actual), Ok(reference)) if actual == reference)
          && fixture
            .samples
            .iter()
            .all(|sample| {
              matches!((sample.1.as_ref(), sample.2.as_ref().map(Result::as_ref)), (Ok(reference), Some(Ok(observed))) if reference == observed)
            })
      },
    )
    .map_err(Box::new)
  }

  #[test]
  fn test_v1_file_with_leap_seconds() -> Result<(), ZoneFixtureError> {
    let bytes = b"TZif\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x01\0\0\0\x01\0\0\0\x1b\0\0\0\0\0\0\0\x01\0\0\0\x04\0\0\0\0\0\0UTC\0\x04\xb2\x58\0\0\0\0\x01\x05\xa4\xec\x01\0\0\0\x02\x07\x86\x1f\x82\0\0\0\x03\x09\x67\x53\x03\0\0\0\x04\x0b\x48\x86\x84\0\0\0\x05\x0d\x2b\x0b\x85\0\0\0\x06\x0f\x0c\x3f\x06\0\0\0\x07\x10\xed\x72\x87\0\0\0\x08\x12\xce\xa6\x08\0\0\0\x09\x15\x9f\xca\x89\0\0\0\x0a\x17\x80\xfe\x0a\0\0\0\x0b\x19\x62\x31\x8b\0\0\0\x0c\x1d\x25\xea\x0c\0\0\0\x0d\x21\xda\xe5\x0d\0\0\0\x0e\x25\x9e\x9d\x8e\0\0\0\x0f\x27\x7f\xd1\x0f\0\0\0\x10\x2a\x50\xf5\x90\0\0\0\x11\x2c\x32\x29\x11\0\0\0\x12\x2e\x13\x5c\x92\0\0\0\x13\x30\xe7\x24\x13\0\0\0\x14\x33\xb8\x48\x94\0\0\0\x15\x36\x8c\x10\x15\0\0\0\x16\x43\xb7\x1b\x96\0\0\0\x17\x49\x5c\x07\x97\0\0\0\x18\x4f\xef\x93\x18\0\0\0\x19\x55\x93\x2d\x99\0\0\0\x1a\x58\x68\x46\x9a\0\0\0\x1b\0\0";
    let expected = (|| {
      TimeZone::new(
        Vec::new(),
        vec![LocalTimeType::new(0, false, Some(b"UTC"))?],
        recorded_leaps(),
        None,
      )
    })();
    check_zone_fixture(bytes, expected, []).map(drop)
  }

  #[test]
  fn test_v2_file() -> Result<(), ZoneFixtureError> {
    let bytes = b"TZif2\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x06\0\0\0\x06\0\0\0\0\0\0\0\x07\0\0\0\x06\0\0\0\x14\x80\0\0\0\xbb\x05\x43\x48\xbb\x21\x71\x58\xcb\x89\x3d\xc8\xd2\x23\xf4\x70\xd2\x61\x49\x38\xd5\x8d\x73\x48\x01\x02\x01\x03\x04\x01\x05\xff\xff\x6c\x02\0\0\xff\xff\x6c\x58\0\x04\xff\xff\x7a\x68\x01\x08\xff\xff\x7a\x68\x01\x0c\xff\xff\x7a\x68\x01\x10\xff\xff\x73\x60\0\x04LMT\0HST\0HDT\0HWT\0HPT\0\0\0\0\0\x01\0\0\0\0\0\x01\0TZif2\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x06\0\0\0\x06\0\0\0\0\0\0\0\x07\0\0\0\x06\0\0\0\x14\xff\xff\xff\xff\x74\xe0\x70\xbe\xff\xff\xff\xff\xbb\x05\x43\x48\xff\xff\xff\xff\xbb\x21\x71\x58\xff\xff\xff\xff\xcb\x89\x3d\xc8\xff\xff\xff\xff\xd2\x23\xf4\x70\xff\xff\xff\xff\xd2\x61\x49\x38\xff\xff\xff\xff\xd5\x8d\x73\x48\x01\x02\x01\x03\x04\x01\x05\xff\xff\x6c\x02\0\0\xff\xff\x6c\x58\0\x04\xff\xff\x7a\x68\x01\x08\xff\xff\x7a\x68\x01\x0c\xff\xff\x7a\x68\x01\x10\xff\xff\x73\x60\0\x04LMT\0HST\0HDT\0HWT\0HPT\0\0\0\0\0\x01\0\0\0\0\0\x01\0\x0aHST10\x0a";
    let expected = (|| {
      TimeZone::new(
        vec![
          Transition::new(-2_334_101_314, 1),
          Transition::new(-1_157_283_000, 2),
          Transition::new(-1_155_436_200, 1),
          Transition::new(-880_198_200, 3),
          Transition::new(-769_395_600, 4),
          Transition::new(-765_376_200, 1),
          Transition::new(-712_150_200, 5),
        ],
        vec![
          LocalTimeType::new(-37_886, false, Some(b"LMT"))?,
          LocalTimeType::new(-37_800, false, Some(b"HST"))?,
          LocalTimeType::new(-34_200, true, Some(b"HDT"))?,
          LocalTimeType::new(-34_200, true, Some(b"HWT"))?,
          LocalTimeType::new(-34_200, true, Some(b"HPT"))?,
          LocalTimeType::new(-36_000, false, Some(b"HST"))?,
        ],
        Vec::new(),
        Some(&TransitionRule::from(LocalTimeType::new(-36_000, false, Some(b"HST"))?)),
      )
    })();
    check_zone_fixture(bytes, expected, [
      (-1_156_939_200, LocalTimeType::new(-34_200, true, Some(b"HDT"))),
      (1_546_300_800, LocalTimeType::new(-36_000, false, Some(b"HST"))),
    ])
    .map(drop)
  }

  #[test]
  fn test_no_tz_string() -> Result<(), ZoneFixtureError> {
    // Guayaquil from macOS 10.11.
    let bytes = b"TZif\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x02\0\0\0\x02\0\0\0\0\0\0\0\x01\0\0\0\x02\0\0\0\x08\xb6\xa4B\x18\x01\xff\xff\xb6h\0\0\xff\xff\xb9\xb0\0\x04QMT\0ECT\0\0\0\0\0";
    let expected = (|| {
      TimeZone::new(
        vec![Transition::new(-1_230_749_160, 1)],
        vec![
          LocalTimeType::new(-18_840, false, Some(b"QMT"))?,
          LocalTimeType::new(-18_000, false, Some(b"ECT"))?,
        ],
        Vec::new(),
        None,
      )
    })();
    check_zone_fixture(bytes, expected, [
      (-1_500_000_000, LocalTimeType::new(-18_840, false, Some(b"QMT"))),
      (0, LocalTimeType::new(-18_000, false, Some(b"ECT"))),
    ])
    .map(drop)
  }

  /// Source designation, its expected retained bytes, and the actual parse outcome.
  type NameReading = (&'static [u8], Option<&'static [u8]>, ZoneResult<TimeZoneName>);

  #[test]
  fn test_tz_ascii_str() -> crate::PredicateTest<Vec<NameReading>> {
    let names: &[&[u8]] = &[
      b"CET", b"CHADT", b"abcdefg", b"UTC+02", b"-1230", b"12345678", b"Solar_Custom_Zone",
    ];
    let valid = names
      .iter()
      .map(|&name| (name, Some(name)))
      .chain([([b'A'; 64].as_slice(), Some([b'A'; 31].as_slice()))]);
    let invalid: &[&[u8]] = &[b"", b"A", b"AB", "\u{2212}0330".as_bytes(), b"\x00123", b"GMT\0\0\0"];
    let readings = valid
      .chain(invalid.iter().map(|&name| (name, None)))
      .map(|(input, expected)| (input, expected, TimeZoneName::new(input)))
      .collect();
    strict_test_support::ensure_that(
      readings,
      "valid ASCII designations survive, long names truncate and invalid names are rejected",
      |rows: &Vec<NameReading>| {
        rows.iter().all(|&(_, wanted, ref actual)| match (wanted, actual.as_ref()) {
          (Some(expected), Ok(name)) => expected == name.as_bytes(),
          (None, Err(&ZoneError::LocalTimeType(_))) => true,
          _ => false,
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// A UTC transition table and the native lookups immediately before and at its boundary.
  type TransitionSamples = (
    Result<TimeZone, ZoneError>,
    [LocalTimeType; 2],
    [Option<Result<LocalTimeType, ZoneError>>; 2],
  );

  /// Transition tables and the rejected table whose footer contradicts its records.
  type TransitionCases = (Vec<TransitionSamples>, ZoneResult<TimeZone>);

  #[test]
  fn test_time_zone() -> crate::PredicateTest<ZoneResult<TransitionCases>> {
    let observed = LocalTimeType::new(3600, false, None).map(|cet| {
      let utc = LocalTimeType::UTC;
      let fixed = TransitionRule::from(cet);
      let tables = [
        (TimeZone::new(vec![], vec![utc], vec![], None), [utc, utc]),
        (TimeZone::new(vec![], vec![utc], vec![], Some(&fixed)), [cet, cet]),
        (TimeZone::new(vec![Transition::new(0, 0)], vec![utc], vec![], None), [utc, utc]),
        (
          TimeZone::new(
            vec![Transition::new(i64::from(i32::MIN), 0), Transition::new(0, 1)],
            vec![utc, cet],
            vec![],
            Some(&fixed),
          ),
          [utc, cet],
        ),
      ];
      let samples: Vec<TransitionSamples> = tables
        .into_iter()
        .map(|(zone, expected)| {
          let offsets = [-1, 0].map(|stamp| zone.as_ref().ok().map(|rules| rules.find_local_time_type(stamp).copied()));
          (zone, expected, offsets)
        })
        .collect();
      (samples, TimeZone::new(vec![Transition::new(0, 0)], vec![utc], vec![], Some(&fixed)))
    });
    let matches_table = |&(ref zone, expected, ref offsets): &TransitionSamples| {
      zone.is_ok()
        && expected
          .iter()
          .zip(offsets)
          .all(|(wanted, actual)| matches!(*actual, Some(Ok(ref kind)) if wanted == kind))
    };
    strict_test_support::ensure_that(
      observed,
      "table and footer cover their own UTC intervals and must agree at their boundary",
      |result| {
        let Ok((ref rows, Err(ZoneError::TimeZone(_)))) = *result else {
          return false;
        };
        rows.iter().all(matches_table)
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// The TZ environment and the results of named and local rule resolution.
  type EnvironmentZone = Result<(String, ZoneResult<TimeZone>, ZoneResult<TimeZone>), env::VarError>;

  /// Configuration probes, including the native result when an optional system zone is missing.
  #[derive(Debug)]
  struct ZoneSettings {
    /// System's named UTC zone, when installed.
    named:       Result<TimeZone, ZoneError>,
    /// Epoch lookup in that named zone.
    named_epoch: Option<Result<LocalTimeType, ZoneError>>,
    /// Offset selected by the empty setting.
    empty:       Result<LocalTimeType, ZoneError>,
    /// POSIX rule with a disallowed extended transition clock.
    invalid:     Result<TimeZone, ZoneError>,
    /// The actual TZ environment and both resolution paths.
    environment: EnvironmentZone,
  }

  #[test]
  fn test_time_zone_from_posix_tz() -> Result<(), Box<strict_test_support::PredicateFailure<ZoneSettings>>> {
    let named = TimeZone::from_posix_tz("UTC");
    let named_epoch = named.as_ref().ok().map(|zone| zone.find_local_time_type(0).copied());
    let empty = TimeZone::from_posix_tz("").and_then(|zone| zone.find_local_time_type(0).copied());
    let invalid = TimeZone::from_posix_tz("EST5EDT,0/0,J365/25");
    let environment = env::var("TZ").map(|setting| {
      let local = TimeZone::local(Some(&setting));
      let direct = TimeZone::from_posix_tz(&setting);
      (setting, local, direct)
    });
    strict_test_support::ensure_that(
      ZoneSettings {
        named,
        named_epoch,
        empty,
        invalid,
        environment,
      },
      "an explicit TZ setting overrides the default file and the empty rule selects UTC",
      |settings| {
        let utc = |kind: &LocalTimeType| kind.offset() == 0;
        let resolves_named_utc = match (settings.named.as_ref(), settings.named_epoch.as_ref().map(Result::as_ref)) {
          (Ok(_), Some(Ok(kind))) => utc(kind),
          // The host may have no installed timezone files.
          (Err(_), None) => true,
          _ => false,
        };
        let env_matches = match settings.environment {
          Ok((_, ref direct, ref local)) => matches!((direct.as_ref(), local.as_ref()), (Ok(first),Ok(second)) if first == second),
          Err(_) => true,
        };
        resolves_named_utc && env_matches && settings.empty.as_ref().is_ok_and(utc) && settings.invalid.is_err()
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn explicit_zone_paths_keep_missing_file_and_invalid_format_errors_distinct()
  -> crate::PredicateTest<io::Result<[ZoneResult<TimeZone>; 2]>> {
    let observed = fs::canonicalize("tests/android/tzdata").map(|existing| {
      let missing_child = existing.join("absent-zone");
      [existing, missing_child].map(|path| TimeZone::from_posix_tz(&format!(":{}", path.display())))
    });
    strict_test_support::ensure_that(
      observed,
      "a required file reports its I/O or TZif decoding failure",
      |probe| matches!(probe,Ok([Err(ZoneError::InvalidTzFile(_)),Err(ZoneError::Io(cause))]) if super::missing_path(cause)),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// UTC seconds bracketing the 2005 leap second, and their reverse conversion.
  type LeapReadings = ([Option<i64>; 4], [Option<i64>; 3]);

  /// Valid UTC lookup, adjacent-year failure, integer conversion failure, and footer validation.
  type AnnualLimits = (
    Result<LocalTimeType, ZoneError>,
    Result<LocalTimeType, ZoneError>,
    Result<LocalTimeType, ZoneError>,
    Result<TimeZone, ZoneError>,
  );

  #[test]
  fn recurring_rules_retain_the_cause_of_unrepresentable_years() -> crate::PredicateTest<Result<AnnualLimits, ZoneError>> {
    use core::error::Error;
    use core::num::TryFromIntError;

    let limits = TransitionRule::from_tz_string(b"STD0DST,M3.1.0,M10.1.0", false).and_then(|rule| {
      let zone = TimeZone::new(vec![], rule.local_time_types().collect(), vec![], Some(&rule))?;
      let first_year = -67_768_100_567_971_200;
      Ok((
        zone.find_local_time_type(0).copied(),
        zone.find_local_time_type(first_year).copied(),
        zone.find_local_time_type(i64::MAX).copied(),
        TimeZone::new(
          vec![Transition::new(first_year, 0)],
          rule.local_time_types().collect(),
          vec![],
          Some(&rule),
        ),
      ))
    });
    strict_test_support::ensure_that(
      limits,
      "annual lookup and footer validation preserve the failing calendar operation",
      |record| {
        let Ok((
          Ok(ref winter),
          Err(ZoneError::FindLocalTimeType("out of range date time")),
          Err(
            ref wide @ ZoneError::YearRange {
              year, ..
            },
          ),
          Err(ZoneError::TimeZone("out of range date time")),
        )) = *record
        else {
          return false;
        };
        winter.offset() == 0 && year > i64::from(i32::MAX) && wide.source().is_some_and(<dyn Error>::is::<TryFromIntError>)
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn test_leap_seconds() -> crate::PredicateTest<Result<LeapReadings, ZoneError>> {
    let time_zone = LocalTimeType::new(0, false, Some(b"UTC")).and_then(|utc| TimeZone::new(Vec::new(), vec![utc], recorded_leaps(), None));
    let readings = time_zone.map(|zone| {
      (
        [1_136_073_621, 1_136_073_622, 1_136_073_623, 1_136_073_624].map(|stamp| zone.unix_leap_time_to_unix_time(stamp)),
        [1_136_073_599, 1_136_073_600, 1_136_073_601].map(|stamp| zone.unix_time_to_unix_leap_time(stamp)),
      )
    });
    strict_test_support::ensure_that(
      readings,
      "the inserted second maps to the repeated Unix second and the inverse selects the later instant",
      |read| {
        read.as_ref().is_ok_and(|&(unix, leap)| {
          unix == [1_136_073_599, 1_136_073_600, 1_136_073_600, 1_136_073_601].map(Some)
            && leap == [1_136_073_621, 1_136_073_623, 1_136_073_624].map(Some)
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Earliest table validation and the latest table's construction and lookup outcomes.
  type LeapLimits = (ZoneResult<TimeZone>, ZoneResult<ZoneResult<LocalTimeType>>);

  #[test]
  fn test_leap_seconds_overflow() -> crate::PredicateTest<LeapLimits> {
    let earliest = TimeZone::new(
      vec![Transition::new(i64::MIN, 0)],
      vec![LocalTimeType::UTC],
      vec![LeapSecond::new(0, 1)],
      Some(&TransitionRule::from(LocalTimeType::UTC)),
    );
    let latest = TimeZone::new(
      vec![Transition::new(i64::MAX, 0)],
      vec![LocalTimeType::UTC],
      vec![LeapSecond::new(0, 1)],
      None,
    )
    .map(|rules| rules.find_local_time_type(i64::MAX).copied());
    strict_test_support::ensure_that(
      (earliest, latest),
      "leap corrections exceeding i64 report rule validation and lookup errors",
      |pair| matches!(pair, (Err(ZoneError::TimeZone(_)), Ok(Err(ZoneError::FindLocalTimeType(_))))),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Rules, clock reading, expected seconds east of UTC and native local resolution.
  type ExtremeTransition = (
    Result<TimeZone, ZoneError>,
    Option<crate::NaiveDateTime>,
    i32,
    Option<Result<crate::MappedLocalTime<LocalTimeType>, ZoneError>>,
  );

  #[test]
  fn test_find_local_time_type_from_local_overflow() -> crate::PredicateTest<[ExtremeTransition; 2]> {
    let wall = crate::NaiveDate::from_ymd_opt(2020, 1, 1).map(|day| day.and_time(crate::NaiveTime::MIN));
    let table = |instant: i64, seconds, index| {
      let shift = LocalTimeType::new(seconds, false, Some(b"FOO"))?;
      let types = if instant.is_negative() {
        vec![shift, LocalTimeType::UTC]
      } else {
        vec![LocalTimeType::UTC, shift]
      };
      TimeZone::new(vec![Transition::new(instant, index)], types, vec![], None)
    };
    let observations = [(i64::MAX, 3600, 1, 0), (i64::MIN, -3600, 0, -3600)].map(|(instant, seconds, index, expected)| {
      let rules = table(instant, seconds, index);
      let mapped = wall
        .zip(rules.as_ref().ok())
        .map(|(local, zone)| zone.find_local_time_type_from_local(local));
      (rules, wall, expected, mapped)
    });
    strict_test_support::ensure_that(
      observations,
      "a representable wall reading resolves even with a transition at either i64 limit",
      |rows| {
        rows.iter().all(
          |&(_, _, expected, ref actual)| matches!(*actual, Some(Ok(crate::MappedLocalTime::Single(kind))) if kind.offset() == expected),
        )
      },
    )
    .map(drop)
    .map_err(Box::new)
  }
}
