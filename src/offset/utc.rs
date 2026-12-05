// This is a part of Chrono.
// See README.md and LICENSE.txt for details.

//! The UTC (Coordinated Universal Time) time zone.

use core::convert::Infallible;
use core::fmt;

#[cfg(feature = "rkyv")]
use rkyv::Archive;
#[cfg(feature = "rkyv")]
use rkyv::Deserialize;
#[cfg(feature = "rkyv")]
use rkyv::Serialize;

use super::FixedOffset;
use super::MappedLocalTime;
use super::Offset;
use super::TimeZone;
#[cfg(feature = "now")]
use crate::ClockError;
#[cfg(feature = "now")]
use crate::DateTime;
use crate::naive::NaiveDateTime;

/// The UTC time zone. This is the most efficient time zone when you don't need the local time.
/// It is also used as an offset (which is also a dummy type).
///
/// Using the [`TimeZone`](./trait.TimeZone.html) methods
/// on the UTC struct is the preferred way to construct `DateTime<Utc>`
/// instances.
///
/// # Example
///
/// ```
/// use chrono::DateTime;
/// use chrono::TimeZone;
/// use chrono::Utc;
///
/// # fn main() -> impl std::process::Termination {
/// let dt = DateTime::from_timestamp(61, 0);
/// let Ok(timestamp) = Utc.timestamp_opt(61, 0);
/// let fields = Utc.with_ymd_and_hms(1970, 1, 1, 0, 1, 1).single();
/// strict_test_support::ensure_eq(
///   [timestamp, fields],
///   [dt, dt],
///   "UTC timestamp and calendar fields agree",
/// )
/// .map(drop)
/// # }
/// ```
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(
  feature = "rkyv",
  derive(Archive, Deserialize, Serialize),
  rkyv(compare(PartialEq), derive(Clone, Copy, PartialEq, Eq, Debug, Hash))
)]
#[cfg_attr(all(feature = "arbitrary", feature = "std"), derive(arbitrary::Arbitrary))]
pub struct Utc;

#[cfg(feature = "now")]
impl Utc {
  /// Samples the current UTC wall time, reporting conversion failure explicitly.
  ///
  /// This performs a fresh platform clock read. It is not monotonic: clock
  /// corrections can move successive samples backward. Times before the Unix
  /// epoch are supported. Precision is limited by the platform clock.
  ///
  /// The native provider returns a [`std::time::SystemTime`] sample with the host's precision.
  /// UEFI applications register their provider through `strict_system_clock::uefi::register`
  /// at startup. On JavaScript WebAssembly targets with `wasmbind`, the sample is a JavaScript
  /// `Date`.
  ///
  /// # Errors
  ///
  /// [`ClockError::Acquisition`] retains the platform error when a native clock read fails.
  /// [`ClockError::Conversion`] retains the sample when it exceeds the supported range.
  ///
  /// ```
  /// # #[cfg(feature = "now")]
  /// # fn main() -> Result<(), chrono::ClockError> {
  /// let current = chrono::Utc::try_now()?;
  /// let timestamp = current.timestamp();
  /// # let _ = timestamp;
  /// # Ok(())
  /// # }
  /// # #[cfg(not(feature = "now"))]
  /// # fn main() {}
  /// ```
  #[cfg(not(all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
  )))]
  #[allow(
    clippy::single_call_fn,
    reason = "exposes fallible native UTC wall-clock sampling independently of local timezone resolution"
  )]
  pub fn try_now() -> Result<DateTime<Self>, ClockError> {
    let sample = strict_system_clock::now()?;
    DateTime::from_system_time(sample).map_err(ClockError::from)
  }

  /// Samples the current UTC wall time from a JavaScript `Date`.
  ///
  /// The sample has millisecond precision and may move backward after a clock
  /// correction. Times before the Unix epoch are supported. Host exceptions
  /// during acquisition are not converted to Rust errors.
  ///
  /// # Errors
  ///
  /// Returns [`ClockError::Conversion`] with the original JavaScript date and its observed
  /// milliseconds if the sample is invalid or exceeds the supported range.
  #[cfg(all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
  ))]
  pub fn try_now() -> Result<DateTime<Self>, ClockError> {
    DateTime::from_js_date(js_sys::Date::new_0()).map_err(ClockError::from)
  }
}

impl TimeZone for Utc {
  type Offset = Self;
  type OffsetError = Infallible;

  fn from_offset(_state: &Self) -> Self {
    Self
  }

  fn offset_from_local_datetime(&self, _local: NaiveDateTime) -> MappedLocalTime<Self> {
    MappedLocalTime::Single(Self)
  }

  fn offset_from_utc_datetime(&self, _utc: NaiveDateTime) -> Result<Self, Self::OffsetError> {
    Ok(Self)
  }
}

impl Offset for Utc {
  fn fix(&self) -> FixedOffset {
    FixedOffset::UTC
  }
}

impl fmt::Debug for Utc {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "Z")
  }
}

impl fmt::Display for Utc {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "UTC")
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for Utc {
  fn format(&self, fmt: defmt::Formatter<'_>) {
    defmt::write!(fmt, "Z");
  }
}
