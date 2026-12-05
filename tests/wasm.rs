//! JavaScript WebAssembly integration tests for Chrono clock readings and date conversion.
//! The wall-clock comparison uses the host's UTC offset in `TZ` and Unix seconds in `NOW`.

#![cfg(all(
  target_family = "wasm",
  feature = "wasmbind",
  feature = "clock",
  not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
))]

use chrono::ClockError;
use chrono::DateTime;
use chrono::DateTimeConversionError;
use chrono::FixedOffset;
use chrono::Local;
use chrono::MappedLocalTime;
use chrono::NaiveDateTime;
use chrono::ParseError;
use chrono::TimeDelta;
use chrono::TimeZone as _;
use chrono::Utc;
use js_sys::Date;
use js_sys::Reflect;
use num_traits::ToPrimitive as _;
use strict_test_support::PredicateFailure;
use strict_test_support::ensure_that;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::wasm_bindgen_test;

/// The external host fixtures and both observed JavaScript clocks.
#[derive(Debug)]
struct HostClock {
  /// Unix seconds supplied by the process launching the suite.
  seconds:   Result<JsValue, JsValue>,
  /// Parsed reference instant from those seconds.
  reference: Option<Result<DateTime<Utc>, ParseError>>,
  /// Host timezone name or UTC displacement.
  zone:      Result<JsValue, JsValue>,
  /// Independent expected offset from the test configuration.
  offset:    Option<Result<FixedOffset, ParseError>>,
  /// UTC and local samples from Chrono's public clock APIs.
  utc:       Result<DateTime<Utc>, ClockError>,
  /// Local sample with the actual host offset.
  local:     Result<DateTime<Local>, ClockError>,
}

#[wasm_bindgen_test]
fn now() -> Result<(), PredicateFailure<HostClock>> {
  let environment =
    Reflect::get(&js_sys::global(), &JsValue::from_str("Bun")).and_then(|bun| Reflect::get(&bun, &JsValue::from_str("env")));
  let setting = |key| {
    environment
      .as_ref()
      .map_err(Clone::clone)
      .and_then(|env| Reflect::get(env, &JsValue::from_str(key)))
  };
  let seconds = setting("NOW");
  let zone = setting("TZ");
  let reference = seconds
    .as_ref()
    .ok()
    .and_then(JsValue::as_string)
    .map(|epoch| NaiveDateTime::parse_from_str(&epoch, "%s").map(|reading| reading.and_utc()));
  let offset = zone.as_ref().ok().and_then(JsValue::as_string).map(|name| {
    let spelling = match name.as_str() {
      "ACST-9:30" => "+09:30",
      "Asia/Katmandu" | "Asia/Kathmandu" => "+05:45",
      "EDT" | "EST4" => "-04:00",
      "EST" => "-05:00",
      "UTC" | "UTC0" => "+00:00",
      numeric => numeric,
    };
    spelling.parse::<FixedOffset>()
  });
  let observed = HostClock {
    seconds,
    reference,
    zone,
    offset,
    utc: Utc::try_now(),
    local: Local::try_now(),
  };
  ensure_that(
    observed,
    "JavaScript time is within five minutes of the host and uses its configured offset",
    |read| {
      read.seconds.as_ref().is_ok_and(JsValue::is_string)
        && read.zone.as_ref().is_ok_and(JsValue::is_string)
        && read.utc.as_ref().is_ok_and(|utc| {
          read.reference.as_ref().is_some_and(|oracle| {
            oracle
              .as_ref()
              .is_ok_and(|expected| utc.signed_duration_since(*expected).abs() < TimeDelta::microseconds(300_000_000))
          })
        })
        && read.local.as_ref().is_ok_and(|local| {
          read
            .offset
            .as_ref()
            .is_some_and(|oracle| oracle.as_ref().is_ok_and(|expected| local.offset() == expected))
        })
    },
  )
  .map(drop)
}

/// Both ownership forms retain the millisecond value of the same JavaScript object.
type JsConversions = (
  Date,
  Result<DateTime<Utc>, DateTimeConversionError>,
  Result<DateTime<Utc>, DateTimeConversionError>,
);

#[wasm_bindgen_test]
fn from_is_exact() -> Result<(), PredicateFailure<JsConversions>> {
  let original = Date::new_0();
  let owned = DateTime::<Utc>::try_from(original.clone());
  let borrowed = DateTime::<Utc>::try_from(&original);
  ensure_that(
    (original, owned, borrowed),
    "owned and borrowed JavaScript dates keep the exact milliseconds",
    |(input, moved, shared)| {
      let milliseconds = input.get_time().to_i64();
      moved
        .as_ref()
        .is_ok_and(|instant| Some(instant.timestamp_millis()) == milliseconds && shared.as_ref().is_ok_and(|from_ref| instant == from_ref))
    },
  )
  .map(drop)
}

/// A local clock reading and the entire mapping of its wall time back into the system timezone.
type LocalRoundTrip = (Result<DateTime<Local>, ClockError>, Option<MappedLocalTime<DateTime<Local>>>);

#[wasm_bindgen_test]
fn local_from_local_datetime() -> Result<(), PredicateFailure<LocalRoundTrip>> {
  let original = Local::try_now();
  let mapped = original
    .as_ref()
    .ok()
    .and_then(DateTime::naive_local)
    .map(|wall| Local.resolve_local_datetime(wall));
  ensure_that((original, mapped), "JavaScript local time round trips to its instant and offset", |(sample, mapping)| {
    matches!((sample, mapping), (Ok(before), Some(MappedLocalTime::Single(after))) if before == after && before.offset() == after.offset())
  }).map(drop)
}

/// An early civil date, its local-time mapping, and the independent JavaScript offset reference.
type EarlyYear = (Option<NaiveDateTime>, Option<MappedLocalTime<DateTime<Local>>>, Date);

#[wasm_bindgen_test]
fn early_local_years_preserve_the_calendar_cycle() -> Result<(), PredicateFailure<[EarlyYear; 5]>> {
  let cases = [(-400, 400, 29_u8), (-1, 399, 28), (0, 400, 29), (99, 499, 28), (100, 100, 28)].map(|(year, host_year, day)| {
    let wall = chrono::NaiveDate::from_ymd_opt(year, 2, u32::from(day)).and_then(|date| date.and_hms_opt(12, 0, 0));
    let observed = wall.map(|time| Local.resolve_local_datetime(time));
    let oracle = Date::new_with_year_month_day_hr_min_sec(host_year, 1, i32::from(day), 12, 0, 0);
    (wall, observed, oracle)
  });
  ensure_that(
    cases,
    "early local years retain their civil date and the offset of the matching Gregorian cycle",
    |samples| {
      samples.iter().all(|(wall, observed, oracle)| {
        let west_seconds = oracle
          .get_timezone_offset()
          .to_i32()
          .and_then(|minutes| minutes.checked_mul(60));
        matches!((wall, observed), (Some(time), Some(MappedLocalTime::Single(instant))) if instant.naive_local() == Some(*time)
        && Some(instant.offset().utc_minus_local()) == west_seconds)
      })
    },
  )
  .map(drop)
}

/// Parsed UTC instant, converted JavaScript object, and all seven host fields.
type JsFields = (Result<DateTime<Utc>, ParseError>, Option<Date>, Option<[u32; 7]>);

#[wasm_bindgen_test]
fn convert_all_parts_with_milliseconds() -> Result<(), PredicateFailure<JsFields>> {
  let instant = "2020-12-01T03:01:55.974Z".parse::<DateTime<Utc>>();
  let converted = instant.as_ref().ok().copied().map(Date::from);
  let fields = converted.as_ref().map(|sample| {
    [
      sample.get_utc_full_year(),
      sample.get_utc_month(),
      sample.get_utc_date(),
      sample.get_utc_hours(),
      sample.get_utc_minutes(),
      sample.get_utc_seconds(),
      sample.get_utc_milliseconds(),
    ]
  });
  ensure_that(
    (instant, converted, fields),
    "JavaScript month numbering and UTC time fields retain millisecond precision",
    |(_, _, observed)| *observed == Some([2020, 11, 1, 3, 1, 55, 974]),
  )
  .map(drop)
}
