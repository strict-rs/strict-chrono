#![no_std]

use chrono::TimeZone;
use chrono::Utc;

pub fn create_time() {
  let _ = Utc.with_ymd_and_hms(2019, 1, 1, 0, 0, 0).unwrap();
}
