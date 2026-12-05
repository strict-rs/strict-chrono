//! Native platform clock conversion tests.

use std::error::Error as _;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use strict_test_support::PredicateFailure;
use strict_test_support::ensure_that;

use crate::DateTime;
use crate::DateTimeConversionError;
use crate::OutOfRangeError;
use crate::TimeDelta;
use crate::Utc;

/// Test the Unix timezone lookup with a per-process `TZ` setting.
#[cfg(all(unix, feature = "clock"))]
mod local_zone {
  use std::env;
  use std::fs;
  use std::process::Command;
  use std::process::Output;
  use std::time::UNIX_EPOCH;

  use strict_test_support::PredicateFailure;
  use strict_test_support::TempDir;
  use strict_test_support::TestFailure;
  use strict_test_support::ensure_that;

  use crate::DateTime;
  use crate::DateTimeConversionError;
  use crate::Local;
  use crate::MappedLocalTime;
  use crate::Utc;

  /// The result of converting the epoch through the fixture's actual Unix timezone rules.
  type LocalReading = Result<DateTime<Local>, DateTimeConversionError>;

  /// Exact libtest name of the child that observes the configured rules.
  const CHILD: &str = "datetime::clock::tests::local_zone::unrepresentable_offset_child";

  #[test]
  fn native_clock_retains_the_sample_when_the_local_offset_cannot_be_represented() -> crate::PredicateTest<Result<Output, TestFailure>> {
    let captured = (|| {
      let directory = TempDir::new("chrono-local-clock")?;
      let zone = directory.child("fixed-offset.tzif");
      let mut tzif = Vec::from(*b"TZif\0");
      tzif.extend([0; 15]);
      // One standard time type and its four-byte designation, with no transitions.
      tzif.extend([0_u32, 0, 0, 0, 1, 4].into_iter().flat_map(u32::to_be_bytes));
      tzif.extend(90_000_i32.to_be_bytes());
      tzif.extend(b"\0\0LCL\0");
      fs::write(&zone, tzif).map_err(|source| TestFailure::Io {
        context: "write a fixed-offset TZif outside the Chrono offset range",
        source,
      })?;
      let executable = env::current_exe().map_err(|source| TestFailure::Io {
        context: "locate the native clock test executable",
        source,
      })?;
      Command::new(executable)
        .args([CHILD, "--exact", "--ignored"])
        .env("TZ", zone)
        .output()
        .map_err(|source| TestFailure::Io {
          context: "run the native clock test with isolated timezone rules",
          source,
        })
    })();
    ensure_that(captured, "the child executed the local conversion assertion", |observation| {
      observation
        .as_ref()
        .is_ok_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).contains(&format!("test {CHILD} ... ok")))
    })
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[ignore = "the parent executes this assertion in a separate process with the TZif fixture"]
  fn unrepresentable_offset_child() -> Result<(), PredicateFailure<LocalReading>> {
    ensure_that(
      DateTime::<Local>::try_from(UNIX_EPOCH),
      "the local conversion retains the native sample and unavailable offset",
      |reading| {
        matches!(reading, Err(DateTimeConversionError::LocalSystemTime { sample, utc, offsets: MappedLocalTime::None })
        if *sample == UNIX_EPOCH && *utc == DateTime::<Utc>::UNIX_EPOCH)
      },
    )
    .map(drop)
  }
}

/// A platform reading and its checked UTC conversion, including any native failure.
#[derive(Debug)]
struct Reading {
  /// Host observation before conversion.
  sample:    SystemTime,
  /// Checked UTC conversion of that observation.
  result:    Result<DateTime<Utc>, DateTimeConversionError>,
  /// Conversion through the public trait.
  via_trait: Result<DateTime<Utc>, DateTimeConversionError>,
  /// Return to the original host representation after a successful calendar conversion.
  roundtrip: Option<Result<SystemTime, crate::SystemTimeRangeError<Utc>>>,
}

impl Reading {
  /// Preserve the input alongside the real conversion result.
  fn new(sample: SystemTime) -> Self {
    let result = DateTime::from_system_time(sample);
    let roundtrip = result.as_ref().ok().map(|instant| SystemTime::try_from(*instant));
    Self {
      sample,
      result,
      via_trait: DateTime::try_from(sample),
      roundtrip,
    }
  }

  /// Compare both public conversions against the signed timestamp oracle.
  fn matches_instant(&self, expected: Option<DateTime<Utc>>) -> bool {
    self.result.as_ref().is_ok_and(|instant| {
      Some(*instant) == expected
        && self.via_trait.as_ref().is_ok_and(|via_trait| via_trait == instant)
        && self
          .roundtrip
          .as_ref()
          .is_some_and(|returned| returned.as_ref().is_ok_and(|sample| *sample == self.sample))
    })
  }
}

/// A signed offset with both available platform readings and their independent UTC oracles.
#[derive(Debug)]
struct EpochCase {
  /// Sample at or after the epoch.
  after:    Option<Reading>,
  /// Sample before the epoch when the host can represent it.
  before:   Option<Reading>,
  /// Expected positive timestamp constructed from seconds and nanoseconds.
  positive: Option<DateTime<Utc>>,
  /// Expected negative timestamp in normalized seconds and nanoseconds.
  negative: Option<DateTime<Utc>>,
}

#[test]
fn preserves_signed_seconds_and_nanoseconds() -> Result<(), PredicateFailure<Vec<EpochCase>>> {
  let observations = [
    (Duration::ZERO, 0, 0, 0, 0),
    #[cfg(not(windows))]
    (Duration::from_nanos(1), 0, 1, -1, 999_999_999),
    (Duration::from_nanos(100), 0, 100, -1, 999_999_900),
    (Duration::from_secs(1), 1, 0, -1, 0),
    #[cfg(not(windows))]
    (Duration::new(1, 1), 1, 1, -2, 999_999_999),
    (Duration::new(1, 100), 1, 100, -2, 999_999_900),
    (
      Duration::new(999_999_999, 999_999_000),
      999_999_999,
      999_999_000,
      -1_000_000_000,
      1_000,
    ),
  ]
  .map(|(distance, seconds, nanos, prior_seconds, prior_nanos)| EpochCase {
    after:    UNIX_EPOCH.checked_add(distance).map(Reading::new),
    before:   UNIX_EPOCH.checked_sub(distance).map(Reading::new),
    positive: DateTime::from_timestamp(seconds, nanos),
    negative: DateTime::from_timestamp(prior_seconds, prior_nanos),
  });
  ensure_that(
    Vec::from(observations),
    "signed clock samples preserve subsecond precision",
    |cases| {
      cases.iter().all(|case| {
        case
          .after
          .as_ref()
          .is_some_and(|reading| reading.matches_instant(case.positive))
          && case
            .before
            .as_ref()
            .is_none_or(|reading| reading.matches_instant(case.negative))
      })
    },
  )
  .map(drop)
}

/// Each endpoint and its adjacent out-of-range reading, where the host can represent them.
#[derive(Debug)]
struct Boundary {
  /// First or last UTC date Chrono can represent.
  endpoint: DateTime<Utc>,
  /// Checked conversion of the calendar endpoint to the host's time range.
  encoded:  Result<SystemTime, crate::SystemTimeRangeError<Utc>>,
  /// Distance to the calendar endpoint.
  distance: Result<Duration, OutOfRangeError>,
  /// Observation at the endpoint, subject to the platform's range.
  last:     Option<Reading>,
  /// Observation one nanosecond beyond the endpoint when distinguishable.
  outside:  Option<Reading>,
}

impl Boundary {
  /// Approach an endpoint from the epoch and try its first adjacent sample.
  fn observe(endpoint: DateTime<Utc>, displacement: TimeDelta, step: fn(&SystemTime, Duration) -> Option<SystemTime>) -> Self {
    let distance = displacement.to_std();
    let last = distance.as_ref().ok().and_then(|&offset| step(&UNIX_EPOCH, offset));
    let outside = last
      .and_then(|instant| step(&instant, Duration::from_nanos(1)))
      .filter(|sample| Some(*sample) != last);
    Self {
      endpoint,
      encoded: SystemTime::try_from(endpoint),
      distance,
      last: last.map(Reading::new),
      outside: outside.map(Reading::new),
    }
  }

  /// Compare the endpoint and its adjacent error to independent calendar arithmetic.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps the platform-dependent endpoint and out-of-range checks together without reducing the retained observations"
  )]
  fn check(&self) -> bool {
    let endpoint_fits_host = match (self.encoded.as_ref(), self.last.as_ref()) {
      (Ok(actual), Some(reading)) => *actual == reading.sample,
      (Err(failure), None) => failure.instant == self.endpoint,
      _ => false,
    };
    endpoint_fits_host && self.distance.is_ok()
      && self
        .last
        .as_ref()
        .is_none_or(|reading| reading.matches_instant(Some(self.endpoint)))
      && self.outside.as_ref().is_none_or(|reading| {
        let Ok(distance) = self.distance else { return false };
        let Some(beyond) = distance.checked_add(Duration::from_nanos(1)) else { return false };
        let sign = if self.endpoint < DateTime::UNIX_EPOCH { "-" } else { "+" };
        matches!(reading.result, Err(ref failure @ DateTimeConversionError::SystemTime { sample })
          if sample == reading.sample && failure.source().is_none()
            && failure.to_string() == format!("system time {sign}{}.{:09} s from the Unix epoch is outside Chrono's calendar range", beyond.as_secs(), beyond.subsec_nanos()))
      })
  }
}

#[test]
fn preserves_calendar_boundaries_and_rejects_adjacent_samples() -> Result<(), PredicateFailure<Vec<Boundary>>> {
  let epoch = DateTime::UNIX_EPOCH;
  let earliest = DateTime::<Utc>::MIN_UTC;
  let latest = DateTime::<Utc>::MAX_UTC;
  ensure_that(
    vec![
      Boundary::observe(earliest, epoch.signed_duration_since(earliest), SystemTime::checked_sub),
      Boundary::observe(latest, latest.signed_duration_since(epoch), SystemTime::checked_add),
    ],
    "calendar endpoints and the first instant beyond each",
    |sides| sides.iter().all(Boundary::check),
  )
  .map(drop)
}

/// The duration oracle and every oversized sample that this platform could supply.
type Overflow = (Result<TimeDelta, OutOfRangeError>, Vec<Reading>);

#[test]
fn retains_duration_failure_and_original_sample() -> Result<(), PredicateFailure<Overflow>> {
  let distance = Duration::from_secs(i64::MAX.unsigned_abs());
  let readings = [UNIX_EPOCH.checked_add(distance), UNIX_EPOCH.checked_sub(distance)]
    .into_iter()
    .flatten()
    .map(Reading::new)
    .collect();
  ensure_that(
    (TimeDelta::from_std(distance), readings),
    "duration overflow retains its sample and source chain",
    |observations: &Overflow| {
      let (Err(expected), ref samples) = *observations else {
        return false;
      };
      samples.iter().all(|reading| {
        let sign = if reading.sample < UNIX_EPOCH { "-" } else { "+" };
        matches!(reading.result, Err(ref failure @ DateTimeConversionError::SystemTimeDuration { sample, source })
        if sample == reading.sample && source == expected
        && failure.source().and_then(|cause| cause.downcast_ref::<OutOfRangeError>()) == Some(&expected)
        && failure.to_string() == format!("system time {sign}9223372036854775807.000000000 s from the Unix epoch cannot be represented relative to the Unix epoch: {source}"))
      })
    },
  )
  .map(drop)
}

#[cfg(feature = "now")]
/// Three observations of the native clock, including any acquisition or conversion failure.
type ClockReadings = [Result<DateTime<Utc>, crate::ClockError>; 3];

#[cfg(feature = "now")]
#[test]
fn acquires_fresh_native_wall_time() -> crate::PredicateTest<ClockReadings> {
  let read = || DateTime::from_system_time(strict_system_clock::now()?).map_err(crate::ClockError::from);
  let readings = [read(), Utc::try_now(), read()];
  ensure_that(
    readings,
    "fresh UTC reading bracketed by native observations",
    |observations| matches!(*observations, [Ok(first), Ok(sample), Ok(last)] if (first.min(last)..=first.max(last)).contains(&sample)),
  )
  .map(drop)
  .map_err(Box::new)
}
