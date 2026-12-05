// Copyright 2012-2014 The Rust Project Developers. See the COPYRIGHT
// file at the top-level directory of this distribution and at
// http://rust-lang.org/COPYRIGHT.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use std::cell::RefCell;
use std::env;
use std::fs;
use std::time::SystemTime;

use super::tz_info::TimeZone;
use crate::FixedOffset;
use crate::MappedLocalTime;
use crate::NaiveDateTime;

/// Read the system offset for a UTC instant.
#[allow(
  clippy::single_call_fn,
  reason = "provides the Unix backend's instant-to-offset boundary using the thread's cached timezone"
)]
pub(super) fn offset_from_utc_datetime(utc: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
  with_zone(|rules| {
    rules
      .find_local_time_type(utc.and_utc().timestamp())
      .ok()
      .and_then(|selected| FixedOffset::east_opt(selected.offset()))
      .map_or(MappedLocalTime::None, MappedLocalTime::Single)
  })
}

/// Preserve both possible offsets when a local wall-clock reading is ambiguous.
#[allow(
  clippy::single_call_fn,
  reason = "provides the Unix backend's wall-time lookup and preserves both offsets for a fold"
)]
pub(super) fn offset_from_local_datetime(local: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
  with_zone(|rules| {
    rules
      .find_local_time_type_from_local(local)
      .map_or(MappedLocalTime::None, |resolved| {
        resolved.and_then(|selected| FixedOffset::east_opt(selected.offset()))
      })
  })
}

thread_local! {
  /// Each thread loads the system rules on its first lookup, after it can read the environment
  /// and filesystem. The empty slot stands for rules that have yet to be loaded.
  static TZ_INFO: RefCell<Option<Cache>> = const { RefCell::new(None) };
}

/// Resolve a local or UTC reading with the thread's current rules.
fn with_zone(resolve: impl FnOnce(&TimeZone) -> MappedLocalTime<FixedOffset>) -> MappedLocalTime<FixedOffset> {
  TZ_INFO
    .try_with(|storage| {
      let Ok(mut slot) = storage.try_borrow_mut() else {
        return MappedLocalTime::None;
      };
      // The clock only throttles metadata checks. A known calendar reading can still be resolved
      // when acquisition fails.
      let sample = strict_system_clock::now().ok();
      let cache = match *slot {
        Some(ref mut existing) => {
          existing.refresh(sample);
          existing
        }
        None => slot.insert(Cache::load(sample)),
      };
      resolve(&cache.zone)
    })
    .unwrap_or(MappedLocalTime::None)
}

/// The setting which selected the cached timezone.
#[derive(Debug, Eq, PartialEq)]
enum Source {
  /// Complete environment setting, including a POSIX rule string if supplied.
  Environment(String),
  /// Last modification of the system localtime link, when the OS provides it.
  LocalTime(Option<SystemTime>),
}

impl Source {
  /// Prefer an explicit process timezone over the system localtime file.
  fn current() -> Self {
    env::var("TZ").map_or_else(
      |_| {
        Self::LocalTime(
          fs::symlink_metadata("/etc/localtime")
            .and_then(|metadata| metadata.modified())
            .ok(),
        )
      },
      Self::Environment,
    )
  }

  /// Reload when switching between the environment and the system file, when the `TZ` value
  /// changes, or when the file's modification time changes.
  ///
  /// If the modification time is unavailable, retry the source on the next check. An unchanged
  /// missing timestamp cannot show that a file or the fallback rule is still current.
  fn needs_reload(&self, previous: &Self) -> bool {
    matches!(self, Self::LocalTime(None)) || self != previous
  }

  /// Read the selected rules. If they are unavailable, try the system timezone name through the
  /// IANA database and use UTC only when neither source yields a rule.
  fn load(&self) -> TimeZone {
    let setting = match *self {
      Self::Environment(ref name) => Some(name.as_str()),
      Self::LocalTime(_) => None,
    };
    TimeZone::local(setting)
      .ok()
      .or_else(fallback_timezone)
      .unwrap_or_else(TimeZone::utc)
  }
}

/// Per-thread timezone rules, source identity and last successful freshness check.
struct Cache {
  /// Rules used for the next offset lookup.
  zone:         TimeZone,
  /// Source that produced the rules.
  source:       Source,
  /// Sample taken when the source was last checked.
  last_checked: Option<SystemTime>,
}

#[cfg(target_os = "aix")]
/// AIX's named timezone directory.
const TZDB_LOCATION: &str = "/usr/share/lib/zoneinfo";

#[cfg(not(any(target_os = "android", target_os = "aix", target_env = "ohos")))]
/// Named timezone directory on Unix systems using individual `TZif` files.
const TZDB_LOCATION: &str = "/usr/share/zoneinfo";

/// Read the IANA timezone selected by the operating system, including bundled mobile databases.
#[allow(
  clippy::single_call_fn,
  reason = "keeps the OS-name fallback and its platform-specific database access separate from primary source selection"
)]
fn fallback_timezone() -> Option<TimeZone> {
  let name = iana_time_zone::get_timezone().ok()?;
  #[cfg(not(any(target_os = "android", target_env = "ohos")))]
  let bytes = fs::read(format!("{TZDB_LOCATION}/{name}")).ok()?;
  #[cfg(any(target_os = "android", target_env = "ohos"))]
  let bytes = crate::offset::local::tz_data::for_zone(&name).ok()??;
  TimeZone::from_tz_data(&bytes).ok()
}

impl Cache {
  /// Load the timezone rules immediately, even when a clock sample is unavailable.
  #[allow(
    clippy::single_call_fn,
    reason = "initializes the source identity, timezone rules and first freshness sample together before caching them"
  )]
  fn load(sample: Option<SystemTime>) -> Self {
    let source = Source::current();
    Self {
      zone: source.load(),
      source,
      last_checked: sample,
    }
  }

  /// Reuse a recent check while less than a second has elapsed. This avoids reading the timezone
  /// setting and filesystem on every lookup, while still picking up infrequent system changes
  /// promptly. A backwards adjustment or a missing clock sample bypasses the delay.
  fn is_fresh(&self, sample: Option<SystemTime>) -> bool {
    sample
      .zip(self.last_checked)
      .is_some_and(|(current, previous)| current.duration_since(previous).is_ok_and(|elapsed| elapsed.as_secs() == 0))
  }

  /// Refresh the source after an elapsed second, a backwards clock adjustment, or a missing sample.
  fn refresh(&mut self, sample: Option<SystemTime>) {
    if self.is_fresh(sample) {
      return;
    }
    let current = Source::current();
    if current.needs_reload(&self.source) {
      self.zone = current.load();
    }
    self.source = current;
    self.last_checked = sample;
  }
}

#[cfg(test)]
mod tests {
  //! Source invalidation and the wall-clock conditions that bypass the refresh delay.
  use std::time::Duration;
  use std::time::UNIX_EPOCH;

  use strict_test_support::ensure_eq;

  use super::Cache;
  use super::Source;
  use super::TimeZone;

  #[test]
  fn refreshes_on_rollback_expiry_and_missing_clock() -> crate::ComparisonTest<[bool; 5]> {
    let cache = Cache {
      zone:         TimeZone::utc(),
      source:       Source::LocalTime(None),
      last_checked: Some(UNIX_EPOCH),
    };
    let samples = [
      Some(UNIX_EPOCH),
      UNIX_EPOCH.checked_add(Duration::from_millis(999)),
      UNIX_EPOCH.checked_add(Duration::from_secs(1)),
      UNIX_EPOCH.checked_sub(Duration::from_secs(1)),
      None,
    ];
    ensure_eq(
      samples.map(|clock| cache.is_fresh(clock)),
      [true, true, false, false, false],
      "a cache hit requires a recent forward clock sample",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn reloads_changed_sources_and_unobservable_metadata() -> crate::ComparisonTest<[bool; 6]> {
    let local = Source::LocalTime(Some(UNIX_EPOCH));
    let unknown = Source::LocalTime(None);
    let named = Source::Environment(String::from("UTC0"));
    let changed = Source::Environment(String::from("EST5"));
    let decisions = [
      local.needs_reload(&local),
      unknown.needs_reload(&unknown),
      local.needs_reload(&unknown),
      named.needs_reload(&local),
      named.needs_reload(&named),
      changed.needs_reload(&named),
    ];
    ensure_eq(
      decisions,
      [false, true, true, true, false, true],
      "the cache compares the full source identity and retries unreadable metadata",
    )
    .map(drop)
    .map_err(Box::new)
  }
}
