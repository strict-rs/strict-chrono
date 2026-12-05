//! Checked JavaScript clock samples, including invalid and out-of-range dates.

#![cfg(all(
  target_family = "wasm",
  feature = "wasmbind",
  not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
))]

#[cfg(test)]
mod tests {
  use chrono::DateTime;
  use chrono::DateTimeConversionError;
  use chrono::Utc;
  use js_sys::Date;
  use num_traits::ToPrimitive as _;
  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_that;
  use wasm_bindgen::JsValue;
  use wasm_bindgen_test::wasm_bindgen_test;

  /// UTC conversion of a JavaScript millisecond sample.
  type Decoded = Result<DateTime<Utc>, DateTimeConversionError>;

  /// Keep the input object and the exact observation returned by the checked conversion.
  #[derive(Debug)]
  struct Reading {
    /// Object originally supplied to Chrono.
    original: Date,
    /// Result captured before any subsequent changes to the object.
    result:   Decoded,
  }

  impl Reading {
    /// Construct a host `Date` and pass the same object to the decoder.
    fn at(milliseconds: f64) -> Self {
      let original = Date::new(&JsValue::from_f64(milliseconds));
      let result = DateTime::from_js_date(original.clone());
      Self {
        original,
        result,
      }
    }
  }

  /// Each source and the instant expected from its signed millisecond value.
  type Samples = Vec<(Reading, Option<DateTime<Utc>>)>;

  #[wasm_bindgen_test]
  fn preserves_signed_milliseconds() -> Result<(), PredicateFailure<Samples>> {
    let samples: Samples = [-1_000_001, -1_000, -1, 0, 1, 1_000, 1_000_001]
      .into_iter()
      .map(|millis| (Reading::at(f64::from(millis)), DateTime::from_timestamp_millis(i64::from(millis))))
      .collect();
    ensure_that(samples, "signed JavaScript milliseconds", |cases| {
      cases
        .iter()
        .all(|&(ref read, expected)| read.result.as_ref().is_ok_and(|utc| Some(*utc) == expected))
    })
    .map(drop)
  }

  #[wasm_bindgen_test]
  fn retains_invalid_date_and_observed_nan() -> Result<(), PredicateFailure<(Reading, f64)>> {
    let invalid = Reading::at(f64::NAN);
    // Change the shared JS object after the failing conversion.
    let changed_to = invalid.original.set_time(0.0);
    ensure_that(
      (invalid, changed_to),
      "invalid date retains the object and original NaN",
      |&(ref reading, returned)| {
        matches!(reading.result, Err(ref failure @ DateTimeConversionError::JsDate { ref sample, milliseconds })
        if sample == &reading.original && returned.to_bits() == 0.0_f64.to_bits()
        && sample.get_time().to_i64() == Some(0) && milliseconds.is_nan()
        && failure.to_string() == "JavaScript date with timestamp NaN ms is invalid or outside Chrono's calendar range")
      },
    )
    .map(drop)
  }

  /// Checked representability of a calendar endpoint and rejection of the host's extremes.
  type Limits = (Vec<(i64, Option<Reading>)>, Vec<(f64, Reading)>);

  #[wasm_bindgen_test]
  fn accepts_calendar_boundaries_and_rejects_outside_dates() -> Result<(), PredicateFailure<Limits>> {
    let endpoints = [DateTime::<Utc>::MIN_UTC, DateTime::<Utc>::MAX_UTC].map(|instant| {
      let millis = instant.timestamp_millis();
      (millis, millis.to_f64().map(Reading::at))
    });
    let outside = [-8_640_000_000_000_000.0, 8_640_000_000_000_000.0].map(|millis| (millis, Reading::at(millis)));
    ensure_that(
      (Vec::from(endpoints), Vec::from(outside)),
      "calendar endpoints and host limits",
      |cases| {
        cases.0.iter().all(|&(millis, ref observed)| {
          observed.as_ref().is_some_and(|read| {
            read
              .result
              .as_ref()
              .is_ok_and(|utc| DateTime::from_timestamp_millis(millis) == Some(*utc))
          })
        }) && cases.1.iter().all(|&(original_ms, ref read)| {
          matches!(read.result, Err(DateTimeConversionError::JsDate { ref sample, milliseconds })
          if sample == &read.original && milliseconds.to_bits() == original_ms.to_bits())
        })
      },
    )
    .map(drop)
  }

  #[cfg(feature = "now")]
  #[wasm_bindgen_test]
  fn acquires_fresh_javascript_wall_time() -> Result<(), PredicateFailure<[Result<DateTime<Utc>, chrono::ClockError>; 3]>> {
    let samples = [
      DateTime::from_js_date(Date::new_0()).map_err(chrono::ClockError::from),
      Utc::try_now(),
      DateTime::from_js_date(Date::new_0()).map_err(chrono::ClockError::from),
    ];
    ensure_that(samples, "fresh host reading at millisecond precision", |observed| {
      matches!(*observed, [Ok(first), Ok(sample), Ok(last)] if (first.min(last)..=first.max(last)).contains(&sample)
        && DateTime::from_timestamp_millis(sample.timestamp_millis()) == Some(sample))
    })
    .map(drop)
  }
}
