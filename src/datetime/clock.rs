//! Checked conversion of platform wall-clock samples.

#[cfg(any(feature = "std", feature = "core-error"))]
use core::error::Error;
use core::fmt;
#[cfg(feature = "std")]
use std::time::SystemTime;

#[cfg(feature = "std")]
pub use system_time::SystemTimeRangeError;
#[cfg(feature = "std")]
use system_time::signed_seconds;

#[cfg(feature = "clock")]
use crate::DateTime;
#[cfg(feature = "std")]
use crate::OutOfRangeError;
#[cfg(feature = "clock")]
use crate::Utc;

/// Failure to acquire a wall-clock reading, represent it in UTC, or find its local offset.
#[cfg(feature = "now")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ClockError {
  /// The platform failed before it supplied a usable native clock sample.
  #[cfg(not(all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
  )))]
  #[error("could not acquire native wall time")]
  Acquisition(#[from] strict_system_clock::ClockError),
  /// The acquired sample could not be represented in Chrono's calendar.
  #[error("could not convert the wall-clock sample to UTC")]
  Conversion(#[from] DateTimeConversionError),
  /// Local timezone rules did not supply a unique offset for the observed UTC instant.
  #[cfg(feature = "clock")]
  #[error("could not resolve a local offset for {utc}")]
  LocalOffset {
    /// The UTC sample that was successfully acquired and converted.
    utc:     DateTime<Utc>,
    /// The complete platform offset lookup result.
    offsets: crate::MappedLocalTime<crate::FixedOffset>,
  },
}

/// A platform sample that cannot be represented in the requested calendar or timezone.
///
/// Each variant retains the original sample. A time before the Unix epoch is
/// supported and is not itself an error.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum DateTimeConversionError {
  /// The sample's distance from the Unix epoch exceeds [`crate::TimeDelta`]'s range.
  #[cfg(feature = "std")]
  SystemTimeDuration {
    /// The original platform sample.
    sample: SystemTime,
    /// The native duration conversion failure.
    source: OutOfRangeError,
  },
  /// The sample is outside [`crate::DateTime::MIN_UTC`] through [`crate::DateTime::MAX_UTC`].
  #[cfg(feature = "std")]
  SystemTime {
    /// The original platform sample.
    sample: SystemTime,
  },
  /// The native sample fits UTC, but local timezone rules did not supply a unique offset.
  #[cfg(feature = "clock")]
  LocalSystemTime {
    /// The original native sample.
    sample:  SystemTime,
    /// Its successfully converted UTC instant.
    utc:     DateTime<Utc>,
    /// The complete offset lookup result.
    offsets: crate::MappedLocalTime<crate::FixedOffset>,
  },
  /// The JavaScript date is invalid or outside Chrono's supported calendar.
  #[cfg(all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
  ))]
  JsDate {
    /// The original JavaScript object, which callers may inspect or recover.
    sample:       js_sys::Date,
    /// The milliseconds observed during conversion, retained even if the object is later mutated.
    milliseconds: f64,
  },
}

impl fmt::Display for DateTimeConversionError {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match *self {
      #[cfg(feature = "std")]
      Self::SystemTimeDuration {
        sample,
        ref source,
      } => {
        write!(
          formatter,
          "system time {} cannot be represented relative to the Unix epoch: {source}",
          signed_seconds(sample)
        )
      }
      #[cfg(feature = "std")]
      Self::SystemTime {
        sample,
      } => write!(
        formatter,
        "system time {} is outside Chrono's calendar range",
        signed_seconds(sample)
      ),
      #[cfg(feature = "clock")]
      Self::LocalSystemTime {
        utc, ..
      } => write!(formatter, "could not resolve a local offset for {utc}"),
      #[cfg(all(
        target_family = "wasm",
        feature = "wasmbind",
        not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
      ))]
      Self::JsDate {
        milliseconds, ..
      } => {
        write!(
          formatter,
          "JavaScript date with timestamp {milliseconds} ms is invalid or outside Chrono's calendar range"
        )
      }
    }
  }
}

#[cfg(any(feature = "std", feature = "core-error"))]
impl Error for DateTimeConversionError {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    match *self {
      #[cfg(feature = "std")]
      Self::SystemTimeDuration {
        ref source, ..
      } => Some(source),
      #[cfg(feature = "std")]
      Self::SystemTime {
        ..
      } => None,
      #[cfg(feature = "clock")]
      Self::LocalSystemTime {
        ..
      } => None,
      #[cfg(all(
        target_family = "wasm",
        feature = "wasmbind",
        not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
      ))]
      Self::JsDate {
        ..
      } => None,
    }
  }
}

/// Interpret the platform epoch in both directions under the native `std` feature.
#[cfg(feature = "std")]
mod system_time {
  use core::fmt;
  use std::time::Duration;
  use std::time::SystemTime;
  use std::time::UNIX_EPOCH;

  use super::DateTimeConversionError;
  use crate::DateTime;
  use crate::NaiveDateTime;
  use crate::TimeDelta;
  use crate::TimeZone;
  use crate::Utc;

  /// The host cannot represent the supplied calendar instant as a `SystemTime`.
  #[derive(thiserror::Error)]
  #[error("system time cannot represent the calendar instant {instant:?}")]
  pub struct SystemTimeRangeError<Zone: TimeZone> {
    /// The entire input, retaining the instant and its original timezone offset.
    pub instant: DateTime<Zone>,
  }

  impl<Zone: TimeZone> fmt::Debug for SystemTimeRangeError<Zone> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
      formatter
        .debug_struct("SystemTimeRangeError")
        .field("instant", &self.instant)
        .finish()
    }
  }

  /// Distance and direction of a native sample relative to the Unix epoch.
  fn epoch_distance(sample: SystemTime) -> (Duration, bool) {
    match sample.duration_since(UNIX_EPOCH) {
      Ok(distance) => (distance, false),
      Err(before) => (before.duration(), true),
    }
  }

  /// Show an out-of-range sample without first narrowing it to a calendar or a signed count.
  pub(super) fn signed_seconds(sample: SystemTime) -> impl fmt::Display {
    let (distance, before_epoch) = epoch_distance(sample);
    let sign = if before_epoch { "-" } else { "+" };
    fmt::from_fn(move |output| {
      write!(
        output,
        "{sign}{}.{:09} s from the Unix epoch",
        distance.as_secs(),
        distance.subsec_nanos()
      )
    })
  }

  impl TryFrom<SystemTime> for DateTime<Utc> {
    type Error = DateTimeConversionError;

    fn try_from(sample: SystemTime) -> Result<Self, Self::Error> {
      let (duration, before_epoch) = epoch_distance(sample);
      let delta = TimeDelta::from_std(duration).map_err(|source| DateTimeConversionError::SystemTimeDuration {
        sample,
        source,
      })?;
      let epoch = Self::UNIX_EPOCH.naive_utc();
      let utc = if before_epoch {
        epoch.checked_sub_signed(delta)
      } else {
        epoch.checked_add_signed(delta)
      };
      utc.map(NaiveDateTime::and_utc).ok_or(DateTimeConversionError::SystemTime {
        sample,
      })
    }
  }

  #[cfg(feature = "clock")]
  impl TryFrom<SystemTime> for DateTime<crate::Local> {
    type Error = DateTimeConversionError;

    fn try_from(sample: SystemTime) -> Result<Self, Self::Error> {
      let utc = DateTime::<Utc>::from_system_time(sample)?;
      utc
        .with_timezone(&crate::Local)
        .map_err(|failure| DateTimeConversionError::LocalSystemTime {
          sample,
          utc,
          offsets: failure.offsets,
        })
    }
  }

  impl<Zone: TimeZone> TryFrom<DateTime<Zone>> for SystemTime {
    type Error = SystemTimeRangeError<Zone>;

    fn try_from(instant: DateTime<Zone>) -> Result<Self, Self::Error> {
      let span = instant.naive_utc().signed_duration_since(DateTime::UNIX_EPOCH.naive_utc());
      let magnitude = span.unsigned_magnitude();
      let sample = if span < TimeDelta::zero() {
        UNIX_EPOCH.checked_sub(magnitude)
      } else {
        UNIX_EPOCH.checked_add(magnitude)
      };
      sample.ok_or(SystemTimeRangeError {
        instant,
      })
    }
  }
}

#[cfg(test)]
#[cfg(all(feature = "std", not(target_family = "wasm")))]
mod tests;
