#![no_std]

use chrono::DateTime;
use chrono::MappedLocalTime;
use chrono::TimeZone;
use chrono::Utc;

/// Construct midnight on January 1, 2019 using only the core calendar API.
pub fn create_time() -> MappedLocalTime<DateTime<Utc>> {
  Utc.with_ymd_and_hms(2019, 1, 1, 0, 0, 0)
}
