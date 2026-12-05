//! Integration tests for checked Chrono archives.

#[cfg(test)]
mod tests {
  use rkyv::api::low::from_bytes;
  use rkyv::rancor::Failure;
  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_that;

  use crate::DateTime;
  use crate::FixedOffset;
  use crate::Month;
  use crate::NaiveDate;
  use crate::NaiveDateTime;
  use crate::Offset as _;
  use crate::TimeDelta;
  use crate::TimeZone;
  use crate::Utc;
  use crate::Weekday;
  use crate::rkyv::ArchiveCheck;
  #[cfg(feature = "clock")]
  use crate::rkyv::ArchiveFailure;
  use crate::rkyv::check_archives;
  use crate::rkyv::inspect_archive;
  use crate::zoned_reading;

  /// Instant equality on its own ignores the stored timezone offset.
  fn same_zoned_reading<Zone: TimeZone>(original: &DateTime<Zone>, decoded: &DateTime<Zone>) -> bool {
    original.naive_utc() == decoded.naive_utc() && original.offset().fix() == decoded.offset().fix()
  }

  /// A successfully constructed datetime fixture and the original and decoded readings.
  type ZonedArchive<Zone> = Option<ArchiveCheck<DateTime<Zone>, 1>>;
  /// Checked archives for the same wall time in UTC and a fixed offset.
  type ZonedArchiveReadings = (ZonedArchive<Utc>, ZonedArchive<FixedOffset>);

  #[test]
  fn rkyv_roundtrips_timezone_aware_values() -> crate::PredicateTest<ZonedArchiveReadings> {
    let calendar = (2024, 2, 29);
    let clock = (23, 59, 59, 999_999_999);
    let utc = zoned_reading(&Utc, calendar, clock)
      .single()
      .map(|reading| check_archives([reading], same_zoned_reading));
    let fixed = FixedOffset::east_opt(19_800)
      .and_then(|zone| zoned_reading(&zone, calendar, clock).single())
      .map(|reading| check_archives([reading], same_zoned_reading));
    ensure_that(
      (utc, fixed),
      "UTC and +05:30 preserve the leap-day time, offset and nanoseconds",
      |readings| matches!(readings, (Some(Ok(_)), Some(Ok(_)))),
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(feature = "clock")]
  fn rkyv_roundtrips_local_datetime() -> Result<(), PredicateFailure<ZonedArchive<crate::Local>>> {
    use crate::Local;

    let local = Local
      .with_ymd_and_hms(2024, 2, 29, 12, 34, 56)
      .earliest()
      .map(|reading| check_archives([reading], same_zoned_reading));
    ensure_that(local, "local archive retains the offset attached to the instant", |reading| {
      matches!(reading, Some(Ok(_)))
    })
    .map(drop)
  }

  /// Checked decoding of an original one-byte archive and a damaged version of the same bytes.
  type DamagedArchive<Reading> = Result<Option<(u8, Result<Reading, Failure>, Result<Reading, Failure>)>, Failure>;

  #[test]
  fn rkyv_rejects_corrupt_enum_discriminant() -> Result<(), PredicateFailure<DamagedArchive<Month>>> {
    let reading = inspect_archive(&Month::January, |bytes| {
      let &[tag] = bytes else { return None };
      let original = from_bytes::<Month, Failure>(bytes);
      let corrupt = from_bytes::<Month, Failure>(&[u8::MAX]);
      Some((tag, original, corrupt))
    });
    ensure_that(
      reading,
      "the valid month tag decodes and its invalid replacement is rejected",
      |archive| matches!(archive, Ok(Some((tag, Ok(Month::January), Err(_)))) if *tag != u8::MAX),
    )
    .map(drop)
  }

  #[test]
  fn rkyv_rejects_truncated_archive() -> Result<(), PredicateFailure<DamagedArchive<Weekday>>> {
    let reading = inspect_archive(&Weekday::Mon, |bytes| {
      let (last, prefix) = bytes.split_last()?;
      Some((*last, from_bytes::<Weekday, Failure>(bytes), from_bytes::<Weekday, Failure>(prefix)))
    });
    ensure_that(
      reading,
      "removing the last byte of a valid Monday archive prevents decoding",
      |archive| matches!(archive, Ok(Some((_, Ok(Weekday::Mon), Err(_))))),
    )
    .map(drop)
  }

  #[test]
  fn rkyv_roundtrips_representative_naive_datetime() -> crate::PredicateTest<Option<ArchiveCheck<NaiveDateTime, 1>>> {
    let leap_day = NaiveDate::from_ymd_opt(2000, 2, 29)
      .and_then(|date| date.and_hms_milli_opt(6, 7, 8, 901))
      .map(|reading| check_archives([reading], PartialEq::eq));
    ensure_that(leap_day, "naive leap-day datetime preserves its 901 milliseconds", |reading| {
      matches!(reading, Some(Ok(_)))
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// Archive checks for both limits of the signed duration and calendar enums.
  type CalendarBounds = (ArchiveCheck<TimeDelta, 2>, ArchiveCheck<Month, 2>, ArchiveCheck<Weekday, 2>);

  #[test]
  fn rkyv_roundtrips_duration_and_enum_boundaries() -> Result<(), Box<PredicateFailure<CalendarBounds>>> {
    let spans = check_archives([TimeDelta::MIN, TimeDelta::MAX], PartialEq::eq);
    let months = check_archives([Month::January, Month::December], PartialEq::eq);
    let weekdays = check_archives([Weekday::Mon, Weekday::Sun], PartialEq::eq);
    ensure_that(
      (spans, months, weekdays),
      "both duration and calendar enum endpoints round-trip",
      |bounds| matches!(bounds, (Ok(_), Ok(_), Ok(_))),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// The fixed-offset bounds, zero offset, and the UTC marker.
  type OffsetBounds = ([(i32, Option<ArchiveCheck<FixedOffset, 1>>); 3], ArchiveCheck<Utc, 1>);

  #[test]
  fn rkyv_roundtrips_offset_boundaries_and_zst() -> Result<(), Box<PredicateFailure<OffsetBounds>>> {
    let fixed = [-86_399, 0, 86_399].map(|seconds| {
      (
        seconds,
        FixedOffset::east_opt(seconds).map(|offset| check_archives([offset], PartialEq::eq)),
      )
    });
    let utc = check_archives([Utc], PartialEq::eq);
    ensure_that((fixed, utc), "offset bounds, zero displacement and UTC round-trip", |samples| {
      samples.1.is_ok() && samples.0.iter().all(|sample| matches!(sample.1, Some(Ok(_))))
    })
    .map(drop)
    .map_err(Box::new)
  }

  /// Absolute calendar endpoints with UTC and fixed zone representations.
  type DateTimeBounds = (ArchiveCheck<DateTime<Utc>, 2>, ArchiveCheck<DateTime<FixedOffset>, 2>);

  #[test]
  fn rkyv_roundtrips_datetime_boundaries() -> Result<(), Box<PredicateFailure<DateTimeBounds>>> {
    let endpoints = [DateTime::<Utc>::MIN_UTC, DateTime::<Utc>::MAX_UTC];
    let utc = check_archives(endpoints, same_zoned_reading);
    let fixed = check_archives(endpoints.map(|datetime| datetime.fixed_offset()), same_zoned_reading);
    ensure_that((utc, fixed), "both extrema preserve their instant and offset", |bounds| {
      matches!(bounds, (Ok(_), Ok(_)))
    })
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(feature = "clock")]
  fn rkyv_roundtrips_local_datetime_boundaries() -> Result<(), ArchiveFailure<DateTime<crate::Local>, 2>> {
    use crate::Local;

    let endpoints =
      [NaiveDateTime::MIN, NaiveDateTime::MAX].map(|instant| DateTime::<Local>::from_naive_utc_and_offset(instant, Utc.fix()));
    check_archives(endpoints, same_zoned_reading).map(drop)
  }
}
