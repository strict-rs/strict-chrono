use core::ops::RangeInclusive;

use super::Days;
use super::MAX_YEAR;
use super::MIN_YEAR;
use super::Months;
use super::NaiveDate;
use crate::Datelike as _;
use crate::TextFailure;
use crate::TimeDelta;
use crate::Weekday;
use crate::naive::internals::YearFlags;
use crate::naive::tests::YEAR_CLASSES;
#[cfg(feature = "rkyv-validation")]
use crate::rkyv::ArchiveFailure;
#[cfg(feature = "rkyv-validation")]
use crate::rkyv::check_archives;
use crate::text_round_trips;

/// Gregorian year, one-based month and day.
type Civil = (i32, u32, u32);

/// Retain what was supplied to the constructor or setter and its optional date.
type DateReading<Input> = (Input, Option<Civil>, Option<NaiveDate>);

/// A failed calendar reading with the full source input.
type DateFailure<Input> = strict_test_support::PredicateFailure<DateReading<Input>>;

/// Construct a calendar date from the fields used throughout these cases.
fn calendar_day((year, month, day): Civil) -> Option<NaiveDate> {
  NaiveDate::from_ymd_opt(year, month, day)
}

/// Compare the public calendar fields independently of the constructor used.
fn civil_fields(calendar: NaiveDate) -> Civil {
  (calendar.year(), calendar.month(), calendar.day())
}

/// Check each constructor result without discarding the failing input.
fn check_dates<Input>(samples: impl IntoIterator<Item = DateReading<Input>>) -> Result<Vec<DateReading<Input>>, DateFailure<Input>> {
  samples
    .into_iter()
    .map(|reading| {
      strict_test_support::ensure_that(
        reading,
        "the date has the expected Gregorian fields or is out of range",
        |&(_, expected, actual)| actual.map(civil_fields) == expected,
      )
    })
    .collect()
}

/// Constructed bounds, maximum time span, and the two private calendar-buffer dates.
type Bounds = ([Option<NaiveDate>; 2], Option<i64>, [NaiveDate; 2]);

#[test]
fn test_date_bounds() -> Result<(), strict_test_support::PredicateFailure<Bounds>> {
  let endpoints = [calendar_day((MIN_YEAR, 1, 1)), calendar_day((MAX_YEAR, 12, 31))];
  let seconds = NaiveDate::MAX
    .signed_duration_since(NaiveDate::MIN)
    .num_seconds()
    .checked_add(86_401);
  strict_test_support::ensure_that(
    (endpoints, seconds, [NaiveDate::BEFORE_MIN, NaiveDate::AFTER_MAX]),
    "packed extrema and their buffer days retain valid calendar flags and bounded duration",
    |&(dates, span, buffer)| {
      dates == [Some(NaiveDate::MIN), Some(NaiveDate::MAX)]
        && span.is_some_and(|count| count < (1_i64 << MAX_BITS))
        && buffer.map(|day| (day.month(), day.day())) == [(12, 31), (1, 1)]
        && buffer.iter().all(|day| day.year_flags() == YearFlags::from_year(day.year()))
    },
  )
  .map(drop)
}

#[test]
fn diff_months() -> Result<(), DateFailure<(Civil, i64)>> {
  let august = (2022, 8, 3);
  let changes = [
    (august, 0_i64, Some(august)),
    (august, 2_147_483_648, None),
    (august, -2_147_483_649, None),
    ((MAX_YEAR, 12, 31), 1, None),
    ((MIN_YEAR, 1, 1), -1, None),
    (august, -24_600, Some((-28, 8, 3))),
    (august, 6, Some((2023, 2, 3))),
    (august, -10, Some((2021, 10, 3))),
    ((2022, 1, 29), 1, Some((2022, 2, 28))),
    ((2022, 10, 29), 16, Some((2024, 2, 29))),
    ((2022, 10, 31), 2, Some((2022, 12, 31))),
    ((2022, 10, 31), -10, Some((2021, 12, 31))),
    (august, 5, Some((2023, 1, 3))),
    (august, -7, Some((2022, 1, 3))),
  ];
  check_dates(changes.map(|(start, shift, expected)| {
    let actual = calendar_day(start).and_then(|clock| {
      let months = Months::new(u32::try_from(shift.unsigned_abs()).ok()?);
      if shift < 0 {
        clock.checked_sub_months(months)
      } else {
        clock.checked_add_months(months)
      }
    });
    ((start, shift), expected, actual)
  }))
  .map(drop)
}

/// Gregorian year, anchor, and all nine dates that share its weekday.
type DoomsdayDates = (i32, Option<NaiveDate>, [Option<NaiveDate>; 9]);

#[test]
fn test_readme_doomsday() -> crate::PredicateTest<DoomsdayDates> {
  (MIN_YEAR..=MAX_YEAR).try_for_each(|year| {
    let february_end = calendar_day((year, 3, 1)).and_then(NaiveDate::pred_opt);
    let dates =
      [(4, 4), (6, 6), (8, 8), (10, 10), (12, 12), (5, 9), (9, 5), (7, 11), (11, 7)].map(|(month, day)| calendar_day((year, month, day)));
    strict_test_support::ensure_that(
      (year, february_end, dates),
      "the nine doomsday dates have the weekday of the last day of February",
      |&(_, anchor, days)| {
        anchor.is_some_and(|last| {
          days
            .iter()
            .all(|day| day.is_some_and(|clock| clock.weekday() == last.weekday()))
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  })
}

#[test]
fn test_date_from_ymd() -> Result<(), DateFailure<Civil>> {
  let cases = [
    ((2012, 0, 1), false),
    ((2012, 1, 1), true),
    ((2012, 2, 29), true),
    ((2014, 2, 29), false),
    ((2014, 3, 0), false),
    ((2014, 3, 1), true),
    ((2014, 3, 31), true),
    ((2014, 3, 32), false),
    ((2014, 12, 31), true),
    ((2014, 13, 1), false),
  ];
  check_dates(cases.map(|(fields, valid)| (fields, valid.then_some(fields), calendar_day(fields)))).map(drop)
}

/// Known one-based ordinals for a leap year and a common year.
const ORDINAL_DATES: [(Civil, u32); 18] = [
  ((2012, 1, 1), 1),
  ((2012, 1, 2), 2),
  ((2012, 2, 1), 32),
  ((2012, 2, 29), 60),
  ((2012, 3, 1), 61),
  ((2012, 4, 9), 100),
  ((2012, 7, 18), 200),
  ((2012, 10, 26), 300),
  ((2012, 12, 31), 366),
  ((2014, 1, 1), 1),
  ((2014, 1, 2), 2),
  ((2014, 2, 1), 32),
  ((2014, 2, 28), 59),
  ((2014, 3, 1), 60),
  ((2014, 4, 10), 100),
  ((2014, 7, 19), 200),
  ((2014, 10, 27), 300),
  ((2014, 12, 31), 365),
];

#[test]
fn test_date_from_yo() -> Result<(), DateFailure<(i32, u32)>> {
  let valid = ORDINAL_DATES.map(|(fields, ordinal)| ((fields.0, ordinal), Some(fields)));
  let invalid = [(2012, 0), (2012, 367), (2012, OVERSIZED_ORDINAL), (2014, 0), (2014, 366)].map(|coordinates| (coordinates, None));
  check_dates(
    valid
      .into_iter()
      .chain(invalid)
      .map(|((year, ordinal), expected)| ((year, ordinal), expected, NaiveDate::from_yo_opt(year, ordinal))),
  )
  .map(drop)
}

/// ISO coordinates, the expected Gregorian components, and the date returned by the constructor.
type IsoReading = ((i32, u32, Weekday), Option<(i32, u32, u32)>, Option<NaiveDate>);

#[test]
fn test_date_from_isoywd() -> Result<(), strict_test_support::PredicateFailure<Vec<IsoReading>>> {
  let mut cases = vec![
    ((2004, 0, Weekday::Sun), None),
    ((2004, 1, Weekday::Mon), Some((2003, 12, 29))),
    ((2004, 1, Weekday::Sun), Some((2004, 1, 4))),
    ((2004, 2, Weekday::Mon), Some((2004, 1, 5))),
    ((2004, 2, Weekday::Sun), Some((2004, 1, 11))),
    ((2004, 52, Weekday::Mon), Some((2004, 12, 20))),
    ((2004, 52, Weekday::Sun), Some((2004, 12, 26))),
    ((2004, 53, Weekday::Mon), Some((2004, 12, 27))),
    ((2004, 53, Weekday::Sun), Some((2005, 1, 2))),
    ((2004, 54, Weekday::Mon), None),
    ((2011, 0, Weekday::Sun), None),
    ((2011, 1, Weekday::Mon), Some((2011, 1, 3))),
    ((2011, 1, Weekday::Sun), Some((2011, 1, 9))),
    ((2011, 2, Weekday::Mon), Some((2011, 1, 10))),
    ((2011, 2, Weekday::Sun), Some((2011, 1, 16))),
    ((2018, 51, Weekday::Mon), Some((2018, 12, 17))),
    ((2018, 51, Weekday::Sun), Some((2018, 12, 23))),
    ((2018, 52, Weekday::Mon), Some((2018, 12, 24))),
    ((2018, 52, Weekday::Sun), Some((2018, 12, 30))),
    ((2018, 53, Weekday::Mon), None),
  ];
  for year in [i32::MIN, i32::MAX] {
    for week in [1, 52, 53] {
      for weekday in Weekday::MONDAY_FIRST {
        cases.push(((year, week, weekday), None));
      }
    }
  }
  let readings = cases
    .into_iter()
    .map(|(input, expected)| {
      let (year, week, weekday) = input;
      (input, expected, NaiveDate::from_isoywd_opt(year, week, weekday))
    })
    .collect();
  strict_test_support::ensure_that(
    readings,
    "ISO weeks resolve across year boundaries and reject unrepresentable years",
    |rows: &Vec<IsoReading>| {
      rows
        .iter()
        .all(|&(_, expected, date)| expected == date.map(|day| (day.year(), day.month(), day.day())))
    },
  )
  .map(drop)
}

/// An ISO week coordinate, its calendar resolution, and the last week in its year.
type IsoCoordinate = (i32, u32, Weekday, Option<NaiveDate>, Option<u32>);

#[test]
fn test_date_from_isoywd_and_iso_week() -> crate::PredicateTest<IsoCoordinate> {
  let weeks = (2000..=2400).flat_map(|year| {
    // December 28 always belongs to the final ISO week of its year.
    let last = calendar_day((year, 12, 28)).map(|day| day.iso_week().week());
    (1..=53).map(move |week| (year, week, last))
  });
  let round_trips = |&(iso_year, iso_week, weekday, actual, limit): &IsoCoordinate| {
    let Some(final_week) = limit else { return false };
    actual.map_or(iso_week > final_week, |day| {
      iso_week <= final_week && day.weekday() == weekday && (day.iso_week().year(), day.iso_week().week()) == (iso_year, iso_week)
    })
  };
  for (year, week, last) in weeks {
    for weekday in Weekday::MONDAY_FIRST {
      let resolved = NaiveDate::from_isoywd_opt(year, week, weekday);
      strict_test_support::ensure_that(
        (year, week, weekday, resolved, last),
        "every ISO week coordinate round-trips across a Gregorian cycle and excess weeks are rejected",
        round_trips,
      )
      .map(drop)?;
    }
  }
  Ok(())
}

/// Original coordinates, date construction, ISO reconstruction, and month length.
type IsoRoundTrip = (Civil, Option<NaiveDate>, Option<NaiveDate>, Option<u8>);

#[test]
fn gregorian_dates_round_trip_via_iso_coordinates() -> crate::PredicateTest<IsoRoundTrip> {
  let resolve_iso = |date: NaiveDate| {
    let week = date.iso_week();
    NaiveDate::from_isoywd_opt(week.year(), week.week(), date.weekday())
  };
  let months = (2000..=2400).flat_map(|year| (1..=12).map(move |month| (year, month)));
  for (year, month) in months {
    let length = NaiveDate::month_length(year, month);
    for day in 1..=31 {
      let fields = (year, month, day);
      let original = calendar_day(fields);
      let rebuilt = original.and_then(resolve_iso);
      strict_test_support::ensure_that(
        (fields, original, rebuilt, length),
        "valid Gregorian dates reconstruct from ISO coordinates",
        |&((_, _, requested), civil, actual, limit)| {
          limit.is_some_and(|last| civil.is_some() == (requested <= u32::from(last))) && actual == civil
        },
      )
      .map(drop)?;
    }
  }
  Ok(())
}

#[test]
fn test_date_from_num_days_from_ce() -> Result<(), strict_test_support::PredicateFailure<DayCountCase>> {
  let minimum = NaiveDate::MIN.common_era_day();
  let maximum = NaiveDate::MAX.common_era_day();
  let cases = [
    (1, Some((1, 1, 1))),
    (2, Some((1, 1, 2))),
    (31, Some((1, 1, 31))),
    (32, Some((1, 2, 1))),
    (59, Some((1, 2, 28))),
    (60, Some((1, 3, 1))),
    (365, Some((1, 12, 31))),
    (366, Some((2, 1, 1))),
    (731, Some((3, 1, 1))),
    (1_096, Some((4, 1, 1))),
    (1_462, Some((5, 1, 1))),
    (146_098, Some((401, 1, 1))),
    (730_486, Some((2001, 1, 1))),
    (719_163, Some((1970, 1, 1))),
    (0, Some((0, 12, 31))),
    (-365, Some((0, 1, 1))),
    (-366, Some((-1, 12, 31))),
    (minimum, Some((MIN_YEAR, 1, 1))),
    (minimum.saturating_sub(1), None),
    (maximum, Some((MAX_YEAR, 12, 31))),
    (maximum.saturating_add(1), None),
    (i32::MIN, None),
    (i32::MAX, None),
  ];
  cases.into_iter().try_for_each(|(count, expected)| {
    strict_test_support::ensure_that(
      (count, NaiveDate::from_num_days_from_ce_opt(count), expected),
      "Common Era day selects the expected calendar fields",
      |&(_, reading, fields)| reading.map(|day| (day.year(), day.month(), day.day())) == fields,
    )
    .map(drop)
  })
}

/// Day count, decoded calendar date, and independent expected year, month and day.
type DayCountCase = (i32, Option<NaiveDate>, Option<(i32, u32, u32)>);

/// Whole-year counts immediately before and on an anniversary, including reversed dates.
type AnniversaryReadings = Option<[Option<u32>; 4]>;

#[test]
fn whole_years_advance_on_the_calendar_anniversary() -> crate::ComparisonTest<AnniversaryReadings> {
  let elapsed = (|| {
    let start = NaiveDate::from_ymd_opt(2020, 6, 15)?;
    let before = NaiveDate::from_ymd_opt(2021, 6, 14)?;
    let anniversary = NaiveDate::from_ymd_opt(2021, 6, 15)?;
    let later = NaiveDate::from_ymd_opt(2021, 7, 1)?;
    Some([
      before.years_since(start),
      anniversary.years_since(start),
      later.years_since(start),
      start.years_since(before),
    ])
  })();
  strict_test_support::ensure_eq(
    elapsed,
    Some([Some(0), Some(1), Some(1), None]),
    "whole years depend on the calendar anniversary",
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn signed_day_counts_round_trip_on_both_sides_of_year_one() -> crate::PredicateTest<Vec<DayCountRoundTrip>> {
  check_day_counts(NaiveDate::from_num_days_from_ce_opt, |day| day.num_days_from_ce()).map(drop)
}

#[test]
fn wide_year_fields_report_invalid_ordinals_and_day_count_overflow() -> crate::ComparisonTest<[Option<i32>; 8]> {
  let fields = [
    (1_000_001, 1),
    (-999_999, 1),
    (i32::MIN, 1),
    (i32::MAX, 1),
    (2000, 0),
    (2000, 367),
    (1900, 366),
    (0, 366),
  ];
  strict_test_support::ensure_eq(
    fields.map(|(year, ordinal)| NaiveDate::checked_common_era_day(year, ordinal)),
    [Some(365_242_501), Some(-365_242_499), None, None, None, None, None, Some(0)],
    "Gregorian cycles, invalid ordinals and the signed day count range",
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_date_from_epoch_days() -> Result<(), DateFailure<i32>> {
  let fixed = [
    (-719_162, (1, 1, 1)),
    (0, (1970, 1, 1)),
    (1, (1970, 1, 2)),
    (2, (1970, 1, 3)),
    (30, (1970, 1, 31)),
    (31, (1970, 2, 1)),
    (58, (1970, 2, 28)),
    (59, (1970, 3, 1)),
    (364, (1970, 12, 31)),
    (365, (1971, 1, 1)),
    (730, (1972, 1, 1)),
    (1096, (1973, 1, 1)),
    (1461, (1974, 1, 1)),
    (13_036, (2005, 9, 10)),
    (-365, (1969, 1, 1)),
    (-366, (1968, 12, 31)),
    (NaiveDate::MIN.to_epoch_days(), (MIN_YEAR, 1, 1)),
    (NaiveDate::MAX.to_epoch_days(), (MAX_YEAR, 12, 31)),
  ];
  let invalid = [
    NaiveDate::MIN.to_epoch_days().saturating_sub(1),
    NaiveDate::MAX.to_epoch_days().saturating_add(1),
    i32::MIN,
    i32::MAX,
  ];
  check_dates(
    fixed
      .map(|(count, expected)| (count, Some(expected), NaiveDate::from_epoch_days(count)))
      .into_iter()
      .chain(invalid.map(|count| (count, None, NaiveDate::from_epoch_days(count)))),
  )
  .map(drop)
}

#[test]
fn signed_epoch_days_round_trip_across_centuries() -> crate::PredicateTest<Vec<DayCountRoundTrip>> {
  check_day_counts(NaiveDate::from_epoch_days, |day| Some(day.to_epoch_days())).map(drop)
}

/// Original count, its decoded date, and the re-encoded count.
type DayCountRoundTrip = (i32, Option<NaiveDate>, Option<i32>);

/// Compare signed epoch counters and their calendar reconstructions over the same range.
fn check_day_counts(
  reconstruct: impl Fn(i32) -> Option<NaiveDate>,
  count_days: impl Fn(NaiveDate) -> Option<i32>,
) -> crate::CheckedSample<Vec<DayCountRoundTrip>> {
  let readings = (-9_999_i32..=10_000)
    .map(|hundred| hundred.saturating_mul(100))
    .map(|count| {
      let calendar = reconstruct(count);
      (count, calendar, calendar.and_then(&count_days))
    })
    .collect::<Vec<_>>();
  strict_test_support::ensure_that(
    readings,
    "the reconstructed calendar date preserves the signed day count",
    |samples| samples.iter().all(|&(expected, _, actual)| actual == Some(expected)),
  )
  .map_err(Box::new)
}

#[test]
fn test_date_from_weekday_of_month_opt() -> Result<(), DateFailure<(Weekday, u8)>> {
  let samples = [
    (Weekday::Tue, 0, None),
    (Weekday::Wed, 1, Some(1)),
    (Weekday::Thu, 1, Some(2)),
    (Weekday::Sun, 1, Some(5)),
    (Weekday::Mon, 1, Some(6)),
    (Weekday::Tue, 1, Some(7)),
    (Weekday::Wed, 2, Some(8)),
    (Weekday::Sun, 2, Some(12)),
    (Weekday::Thu, 3, Some(16)),
    (Weekday::Thu, 4, Some(23)),
    (Weekday::Thu, 5, Some(30)),
    (Weekday::Fri, 5, Some(31)),
    (Weekday::Sat, 5, None),
  ];
  check_dates(samples.map(|(weekday, occurrence, expected)| {
    (
      (weekday, occurrence),
      expected.map(|day| (2018, 8, day)),
      NaiveDate::from_weekday_of_month_opt(2018, 8, weekday, occurrence),
    )
  }))
  .map(drop)
}

/// Coordinate constructors using the month and day or ordinal in the same civil year.
type OrdinalConstructors = (Civil, u32, [Option<NaiveDate>; 2]);

#[test]
fn test_date_fields() -> crate::PredicateTest<Vec<OrdinalConstructors>> {
  let samples = ORDINAL_DATES.map(|(fields, ordinal)| (fields, ordinal, [calendar_day(fields), NaiveDate::from_yo_opt(fields.0, ordinal)]));
  strict_test_support::ensure_that(
    Vec::from(samples),
    "ordinal and month-day constructors agree on all published fields",
    |rows| {
      rows.iter().all(|&(fields, ordinal, [civil, counted])| {
        civil == counted && civil.is_some_and(|calendar| civil_fields(calendar) == fields && calendar.ordinal() == ordinal)
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// Civil date, expected weekday, and the native calendar construction.
type WeekdayReading = (Civil, Weekday, Option<NaiveDate>);

#[test]
fn test_date_weekday() -> crate::PredicateTest<Vec<WeekdayReading>> {
  let samples = [
    ((1582, 10, 15), Weekday::Fri),
    ((1875, 5, 20), Weekday::Thu),
    ((2000, 1, 1), Weekday::Sat),
  ]
  .map(|(fields, expected)| (fields, expected, calendar_day(fields)));
  strict_test_support::ensure_that(Vec::from(samples), "historic dates retain their Gregorian weekdays", |rows| {
    rows
      .iter()
      .all(|&(_, expected, actual)| actual.is_some_and(|day| day.weekday() == expected))
  })
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_date_with_fields() -> Result<(), DateFailure<Civil>> {
  let leap = calendar_day((2000, 2, 29));
  let years = [
    (-400, true),
    (-100, false),
    (1600, true),
    (1900, false),
    (2000, true),
    (2001, false),
    (2004, true),
    (i32::MAX, false),
  ]
  .map(|(year, valid)| {
    let fields = (year, 2, 29);
    (fields, valid.then_some(fields), leap.and_then(|clock| clock.with_year(year)))
  });
  let april = calendar_day((2000, 4, 30));
  let months = [
    (0, false),
    (1, true),
    (2, false),
    (3, true),
    (4, true),
    (12, true),
    (13, false),
    (u32::MAX, false),
  ]
  .map(|(month, valid)| {
    let fields = (2000, month, 30);
    (fields, valid.then_some(fields), april.and_then(|clock| clock.with_month(month)))
  });
  let february = calendar_day((2000, 2, 8));
  let days = [(0, false), (1, true), (29, true), (30, false), (u32::MAX, false)].map(|(day, valid)| {
    let fields = (2000, 2, day);
    (fields, valid.then_some(fields), february.and_then(|clock| clock.with_day(day)))
  });
  check_dates(years.into_iter().chain(months).chain(days)).map(drop)
}

#[test]
fn test_date_with_ordinal() -> Result<(), DateFailure<(i32, u32)>> {
  let samples = [
    (2000, 0, None),
    (2000, 1, Some((1, 1))),
    (2000, 60, Some((2, 29))),
    (2000, 61, Some((3, 1))),
    (2000, 366, Some((12, 31))),
    (2000, 367, None),
    (2000, OVERSIZED_ORDINAL, None),
    (1999, 366, None),
    (1999, u32::MAX, None),
  ];
  check_dates(samples.map(|(year, ordinal, md)| {
    (
      (year, ordinal),
      md.map(|(month, day)| (year, month, day)),
      calendar_day((year, 5, 5)).and_then(|clock| clock.with_ordinal(ordinal)),
    )
  }))
  .map(drop)
}

/// A year and day counts for January 1 and the preceding December 31.
type NewYearCounts = (i32, Option<i32>, Option<i32>);

#[test]
fn test_date_num_days_from_ce() -> crate::PredicateTest<NewYearCounts> {
  (-9_999_i32..=10_000).try_for_each(|year| {
    let january = NaiveDate::from_ymd_opt(year, 1, 1).and_then(|day| day.num_days_from_ce());
    let december = NaiveDate::from_ymd_opt(year.saturating_sub(1), 12, 31).and_then(|day| day.num_days_from_ce());
    strict_test_support::ensure_that(
      (year, january, december),
      "January 1 follows December 31 and year one starts at day one",
      |&(civil_year, first, previous)| {
        first.is_some() && first == previous.and_then(|day| day.checked_add(1)) && (civil_year != 1 || first == Some(1))
      },
    )
    .map(drop)
    .map_err(Box::new)
  })
}

#[test]
fn test_date_to_epoch_days() -> crate::PredicateTest<NewYearCounts> {
  (-9_999_i32..=10_000).try_for_each(|year| {
    let first = calendar_day((year, 1, 1)).map(NaiveDate::to_epoch_days);
    let last = calendar_day((year.saturating_sub(1), 12, 31)).map(NaiveDate::to_epoch_days);
    strict_test_support::ensure_that(
      (year, first, last),
      "New Year's Day immediately follows the previous signed epoch day",
      |&(current, start, end)| {
        start.is_some() && start == end.and_then(|count| count.checked_add(1)) && (current != 1970 || start == Some(0))
      },
    )
    .map(drop)
    .map_err(Box::new)
  })
}

#[test]
fn adjacent_dates_cross_months_years_and_the_leap_day() -> Result<(), DateFailure<Civil>> {
  let pairs = [
    ((2014, 5, 6), (2014, 5, 7)),
    ((2014, 5, 31), (2014, 6, 1)),
    ((2014, 12, 31), (2015, 1, 1)),
    ((2016, 2, 28), (2016, 2, 29)),
    ((2016, 2, 29), (2016, 3, 1)),
  ];
  let adjacent = pairs.into_iter().flat_map(|(before, after)| {
    [
      (before, Some(after), calendar_day(before).and_then(NaiveDate::succ_opt)),
      (after, Some(before), calendar_day(after).and_then(NaiveDate::pred_opt)),
    ]
  });
  let extremes = [
    (civil_fields(NaiveDate::MAX), None, NaiveDate::MAX.succ_opt()),
    (civil_fields(NaiveDate::MIN), None, NaiveDate::MIN.pred_opt()),
  ];
  check_dates(adjacent.chain(extremes)).map(drop)
}

/// Signed and unsigned calendar shifts and the elapsed time between their endpoints.
#[derive(Debug)]
struct ShiftedDay {
  /// Original calendar date.
  start:       Option<NaiveDate>,
  /// Signed displacement before dropping fractional days.
  span:        Option<TimeDelta>,
  /// Independently expected Gregorian destination.
  destination: Option<Civil>,
  /// Signed addition, subtraction of the negated span and unsigned calendar-day shift.
  shifted:     [Option<NaiveDate>; 3],
  /// Whole-day differences in both directions.
  difference:  Option<(TimeDelta, TimeDelta)>,
}

impl ShiftedDay {
  /// Apply a signed count through the unsigned day APIs, including negative displacements.
  fn by_days(date: NaiveDate, count: i64) -> Option<NaiveDate> {
    let magnitude = Days::new(count.unsigned_abs());
    if count.is_negative() {
      date.checked_sub_days(magnitude)
    } else {
      date.checked_add_days(magnitude)
    }
  }

  /// Compare each shift with the reference destination and check both elapsed durations.
  #[allow(
    clippy::single_call_fn,
    reason = "checks three shift APIs against the same calendar oracle and verifies signed differences in both directions"
  )]
  fn agrees(&self) -> bool {
    let (Some(origin), Some(span)) = (self.start, self.span) else {
      return false;
    };
    if self.shifted.map(|date| date.map(civil_fields)) != [self.destination; 3] {
      return false;
    }
    match (self.destination, self.difference) {
      (None, None) => true,
      (Some(end), Some((forward, backward))) => {
        let inverse = calendar_day(end)
          .zip(TimeDelta::zero().checked_sub(span))
          .and_then(|(last, reverse_span)| Self::by_days(last, reverse_span.num_days()));
        inverse == Some(origin)
          && Some(forward) == TimeDelta::try_days(span.num_days())
          && Some(backward) == TimeDelta::zero().checked_sub(forward)
      }
      _ => false,
    }
  }
}

#[test]
fn calendar_days_and_signed_spans_agree_on_truncation_and_boundaries() -> Result<(), strict_test_support::PredicateFailure<Vec<ShiftedDay>>>
{
  let january = (2014, 1, 1);
  let origin = (0, 1, 1);
  let maximum = i64::from(MAX_DAYS_FROM_YEAR_0);
  let minimum = i64::from(MIN_DAYS_FROM_YEAR_0);
  let days = [
    (january, 0, Some(january)),
    (january, 1, Some((2014, 1, 2))),
    (january, -1, Some((2013, 12, 31))),
    (january, 364, Some((2014, 12, 31))),
    (january, 367, Some((2015, 1, 3))),
    (january, 1461, Some((2018, 1, 1))),
    (january, 146_097, Some((2414, 1, 1))),
    ((-7, 1, 1), 4383, Some((5, 1, 1))),
    (origin, maximum, Some((MAX_YEAR, 12, 31))),
    (origin, maximum.saturating_add(1), None),
    (origin, minimum, Some((MIN_YEAR, 1, 1))),
    (origin, minimum.saturating_sub(1), None),
  ];
  let shifts = days
    .map(|(start, count, end)| (start, TimeDelta::try_days(count), end))
    .into_iter()
    .chain([
      (january, TimeDelta::try_seconds(86_399), Some(january)),
      (january, TimeDelta::try_seconds(-86_399), Some(january)),
      (origin, Some(TimeDelta::MAX), None),
      (origin, Some(TimeDelta::MIN), None),
    ]);
  let observations = shifts
    .map(|(fields, span, destination)| {
      let start = calendar_day(fields);
      let operands = start.zip(span);
      let shifted = [
        operands.and_then(|(clock, delta)| clock.checked_add_signed(delta)),
        operands.and_then(|(clock, delta)| clock.checked_sub_signed(-delta)),
        operands.and_then(|(clock, delta)| ShiftedDay::by_days(clock, delta.num_days())),
      ];
      let difference = start
        .zip(destination.and_then(calendar_day))
        .map(|(first, last)| (last.signed_duration_since(first), first.signed_duration_since(last)));
      ShiftedDay {
        start,
        span,
        destination,
        shifted,
        difference,
      }
    })
    .collect();
  strict_test_support::ensure_that(
    observations,
    "signed and whole-day shifts agree, report overflow, and invert to the truncated difference",
    |rows: &Vec<ShiftedDay>| rows.iter().all(ShiftedDay::agrees),
  )
  .map(drop)
}

/// Successive signed shifts and the six overflowing date operators.
type DateShifts = [Option<NaiveDate>; 10];

#[test]
fn date_operators_chain_checked_shifts_and_report_each_range_boundary()
-> Result<(), strict_test_support::ComparisonFailure<DateShifts, DateShifts>> {
  let october = NaiveDate::from_ymd_opt(2016, 10, 1);
  let forward = october.and_then(|date| date + TimeDelta::try_days(10)?);
  let november = forward.and_then(|date| date + TimeDelta::try_days(30)?);
  let backward = forward.and_then(|date| date - TimeDelta::try_days(10)?);
  let september = backward.and_then(|date| date - TimeDelta::try_days(2)?);
  let one_day = TimeDelta::try_days(1);
  let actual = [
    forward,
    november,
    backward,
    september,
    one_day.and_then(|span| NaiveDate::MAX + span),
    one_day.and_then(|span| NaiveDate::MIN - span),
    NaiveDate::MAX + Days::new(1),
    NaiveDate::MIN - Days::new(1),
    NaiveDate::MAX + Months::new(1),
    NaiveDate::MIN - Months::new(1),
  ];
  let expected = [
    NaiveDate::from_ymd_opt(2016, 10, 11),
    NaiveDate::from_ymd_opt(2016, 11, 10),
    october,
    NaiveDate::from_ymd_opt(2016, 9, 29),
    None,
    None,
    None,
    None,
    None,
    None,
  ];
  strict_test_support::ensure_eq(actual, expected, "signed shifts compose and each date operator reports overflow").map(drop)
}

/// A date's calendar fields, expected spelling, and the four rendered forms.
type DateText = (Civil, &'static str, Option<[String; 4]>);

#[test]
fn test_date_fmt() -> crate::PredicateTest<Vec<DateText>> {
  let readings = [
    ((2012, 3, 4), "2012-03-04"),
    ((0, 3, 4), "0000-03-04"),
    ((-307, 3, 4), "-0307-03-04"),
    ((12_345, 3, 4), "+12345-03-04"),
    ((1234, 5, 6), "1234-05-06"),
    ((12_345, 6, 7), "+12345-06-07"),
  ]
  .map(|(fields, expected)| {
    let printed = calendar_day(fields).map(|clock| {
      [
        clock.to_string(),
        format!("{clock:?}"),
        format!("{clock:+30?}"),
        format!("{clock:30?}"),
      ]
    });
    (fields, expected, printed)
  });
  strict_test_support::ensure_that(
    Vec::from(readings),
    "ISO date years have the required sign and ignore overall format width",
    |rows| {
      rows
        .iter()
        .all(|&(_, expected, ref printed)| printed.as_ref().is_some_and(|forms| forms.iter().all(|text| text == expected)))
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn test_date_from_str() -> Result<(), TextFailure<NaiveDate>> {
  let valid = [
    "-0000000123456-1-2", "    -123456 - 1 - 2    ", "-12345-1-2", "-1234-12-31", "-7-6-5", "350-2-28", "360-02-29", "0360-02-29",
    "2015-2 -18", "2015-02-18", "+70-2-18", "+70000-2-18", "+00007-2-18",
  ];
  let invalid = [
    "",                     // empty
    "x",                    // invalid
    "Fri, 09 Aug 2013 GMT", // valid date, wrong format
    "Sat Jun 30 2012",      // valid date, wrong format
    "1441497364.649",       // valid datetime, wrong format
    "+1441497364.649",      // valid datetime, wrong format
    "+1441497364",          // valid datetime, wrong format
    "2014/02/03",           // valid date, wrong format
    "2014",                 // datetime missing data
    "2014-01",              // datetime missing data
    "2014-01-00",           // invalid day
    "2014-11-32",           // invalid day
    "2014-13-01",           // invalid month
    "2014-13-57",           // invalid month, day
    "9999999-9-9",          // invalid year (out of bounds)
  ];
  text_round_trips::<NaiveDate>(&valid, &invalid).map(drop)
}

/// Source, pattern, expected coordinates, and native parsed date or error.
type ParsedDate = (&'static str, &'static str, Option<Civil>, crate::ParseResult<NaiveDate>);

#[test]
fn test_date_parse_from_str() -> crate::PredicateTest<Vec<ParsedDate>> {
  let examples = [
    ("2014-5-7T12:34:56+09:30", "%Y-%m-%dT%H:%M:%S%z", Some((2014, 5, 7))),
    ("2015-W06-1=2015-033 Q1", "%G-W%V-%u = %Y-%j Q%q", Some((2015, 2, 2))),
    ("Fri, 09 Aug 13", "%a, %d %b %y", Some((2013, 8, 9))),
    ("Sat, 09 Aug 2013", "%a, %d %b %Y", None),
    ("2014-57", "%Y-%m-%d", None),
    ("2014", "%Y", None),
    ("2014-5-7 Q3", "%Y-%m-%d Q%q", None),
    ("2020-01-0", "%Y-%W-%w", Some((2020, 1, 12))),
    ("2019-01-0", "%Y-%W-%w", Some((2019, 1, 13))),
  ];
  let readings = examples.map(|(text, pattern, expected)| (text, pattern, expected, NaiveDate::parse_from_str(text, pattern)));
  strict_test_support::ensure_that(
    Vec::from(readings),
    "calendar fields must agree while time and offset are ignored",
    |rows| {
      rows
        .iter()
        .all(|&(_, _, expected, parsed)| parsed.ok().map(civil_fields) == expected)
    },
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn iterators_stop_at_both_calendar_limits() -> crate::PredicateTest<Option<[Vec<NaiveDate>; 4]>> {
  let paths: Option<[Vec<NaiveDate>; 4]> = (|| {
    Some([
      NaiveDate::from_ymd_opt(MAX_YEAR, 12, 29)?.iter_days().take(4).collect(),
      NaiveDate::MIN.iter_days().take(3).rev().take(2).collect(),
      NaiveDate::from_ymd_opt(MAX_YEAR, 12, 12)?.iter_weeks().take(4).collect(),
      NaiveDate::MIN.iter_weeks().take(3).rev().take(2).collect(),
    ])
  })();
  let endpoints = [
    [(MAX_YEAR, 12, 29), (MAX_YEAR, 12, 30)],
    [(MIN_YEAR, 1, 3), (MIN_YEAR, 1, 2)],
    [(MAX_YEAR, 12, 12), (MAX_YEAR, 12, 19)],
    [(MIN_YEAR, 1, 15), (MIN_YEAR, 1, 8)],
  ];
  strict_test_support::ensure_that(
    paths,
    "day and week iterators yield each representable step and then stop",
    |read| {
      read.as_ref().is_some_and(|walks| {
        walks.iter().zip(endpoints).all(|(walk, expected)| {
          walk.len() == expected.len()
            && walk
              .iter()
              .zip(expected)
              .all(|(day, (year, month, number))| Some(*day) == NaiveDate::from_ymd_opt(year, month, number))
        })
      })
    },
  )
  .map(drop)
  .map_err(Box::new)
}

/// A forward iterator's lower and upper bound at the full and short calendar ranges.
type CalendarHints = [(usize, Option<usize>); 4];

/// Every returned date and the bounds before each step through a short range.
type CalendarWalk = ([Option<NaiveDate>; 5], CalendarHints);

/// Take the final date, the first date, and the middle date, then poll both ends again.
fn walk_both_ends(mut dates: impl DoubleEndedIterator<Item = NaiveDate>) -> CalendarWalk {
  let initial = dates.size_hint();
  let last = dates.next_back();
  let after_back = dates.size_hint();
  let first = dates.next();
  let after_front = dates.size_hint();
  let middle = dates.nth_back(0);
  let after_middle = dates.size_hint();
  ([last, first, middle, dates.next(), dates.next_back()], [
    initial, after_back, after_front, after_middle,
  ])
}

#[test]
fn both_ends_share_the_remaining_calendar_steps() -> crate::ComparisonTest<Option<[CalendarWalk; 2]>> {
  let december = |day| NaiveDate::from_ymd_opt(MAX_YEAR, 12, day);
  let observed = december(28)
    .zip(december(8))
    .map(|(daily, weekly)| [walk_both_ends(daily.iter_days()), walk_both_ends(weekly.iter_weeks())]);
  let bounds = [3, 2, 1, 0].map(|left| (left, Some(left)));
  let expected = [
    ([december(30), december(28), december(29), None, None], bounds),
    ([december(22), december(8), december(15), None, None], bounds),
  ];
  strict_test_support::ensure_eq(
    observed,
    Some(expected),
    "both ends consume one range on the original day or weekday",
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn skipping_past_the_back_exhausts_both_ends() -> crate::ComparisonTest<Option<[Option<NaiveDate>; 6]>> {
  let actual = NaiveDate::MAX.checked_sub_days(Days::new(22)).map(|start| {
    let mut days = start.iter_days();
    let mut weeks = start.iter_weeks();
    [
      days.nth_back(22),
      days.next(),
      days.next_back(),
      weeks.nth_back(usize::MAX),
      weeks.next_back(),
      weeks.next(),
    ]
  });
  strict_test_support::ensure_eq(
    actual,
    Some([None; 6]),
    "oversized skips exhaust the iterator without wrapping the count",
  )
  .map(drop)
  .map_err(Box::new)
}

#[test]
fn forward_size_hints_preserve_the_platform_length_limit() -> crate::ComparisonTest<Option<CalendarHints>> {
  let actual = NaiveDate::MAX.checked_sub_days(Days::new(8)).map(|near| {
    [
      near.iter_days().size_hint(),
      near.iter_weeks().size_hint(),
      NaiveDate::MIN.iter_days().size_hint(),
      NaiveDate::MIN.iter_weeks().size_hint(),
    ]
  });
  let full_days = NaiveDate::MAX.to_epoch_days().abs_diff(NaiveDate::MIN.to_epoch_days());
  let expected =
    [8, 1, full_days, full_days.div_euclid(7)].map(|steps| usize::try_from(steps).map_or((usize::MAX, None), |count| (count, Some(count))));
  strict_test_support::ensure_eq(
    actual,
    Some(expected),
    "every representable length is exact and an oversized bound never wraps",
  )
  .map(drop)
  .map_err(Box::new)
}

/// The date, chosen weekday origin, observed week number and expected numerical range.
type WeekNumber = (Option<NaiveDate>, Weekday, Option<i32>, RangeInclusive<i32>);

#[test]
fn test_weeks_from() -> Result<(), strict_test_support::PredicateFailure<WeekNumber>> {
  let weekdays = Weekday::MONDAY_FIRST;
  let check = |calendar_day: Option<NaiveDate>, origin, expected| {
    let observed = calendar_day.map(|day| day.weeks_from(origin));
    strict_test_support::ensure_that(
      (calendar_day, origin, observed, expected),
      "week number relative to the selected weekday",
      |reading: &WeekNumber| reading.2.is_some_and(|week| reading.3.contains(&week)),
    )
  };
  for (year, starts_on) in [
    (2019, Weekday::Tue),
    (2020, Weekday::Wed),
    (2021, Weekday::Fri),
    (2022, Weekday::Sat),
    (2023, Weekday::Sun),
    (2024, Weekday::Mon),
    (2025, Weekday::Wed),
    (2026, Weekday::Thu),
  ] {
    for origin in weekdays {
      let first = i32::from(origin == starts_on);
      check(NaiveDate::from_ymd_opt(year, 1, 1), origin, first..=first).map(drop)?;
      check(NaiveDate::from_ymd_opt(year, 12, 31), origin, 52..=53).map(drop)?;
    }
  }
  let base = NaiveDate::from_ymd_opt(2019, 1, 1);
  for origin in weekdays {
    for displacement in 1..146_400 {
      check(base.and_then(|day| day + Days::new(displacement)), origin, 0..=53).map(drop)?;
    }
  }
  Ok(())
}

#[test]
fn test_with_0_overflow() -> crate::PredicateTest<Option<[Option<NaiveDate>; 3]>> {
  let readings = calendar_day((2023, 4, 18)).map(|clock| {
    [
      clock.with_month0(u32::MAX),
      clock.with_day0(u32::MAX),
      clock.with_ordinal0(u32::MAX),
    ]
  });
  strict_test_support::ensure_that(readings, "each zero-based setter rejects the maximum unsigned count", |results| {
    *results == Some([None; 3])
  })
  .map(drop)
  .map_err(Box::new)
}

/// Civil year, its first day, and its date at ordinal 366 when present.
type LeapYearDates = (i32, Option<NaiveDate>, Option<NaiveDate>);

#[test]
fn test_leap_year() -> crate::PredicateTest<LeapYearDates> {
  (0..=MAX_YEAR).try_for_each(|year| {
    let start = calendar_day((year, 1, 1));
    let final_ordinal = start.and_then(|first| first.with_ordinal(366));
    let expected = year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0);
    strict_test_support::ensure_that(
      (year, start, final_ordinal),
      "Gregorian divisibility agrees with leap-year flags and ordinal 366",
      |&(_, calendar, end)| calendar.is_some_and(|first| first.leap_year() == expected && expected == end.is_some()),
    )
    .map(drop)
    .map_err(Box::new)
  })
}

/// A calendar year and ordinal, its independent weekday and class, and the packed round trip.
type OrdinalReading = (i32, u32, YearFlags, Weekday, Option<NaiveDate>, Option<NaiveDate>);

#[test]
fn weekdays_and_iso_weeks_cover_every_dominical_class() -> crate::PredicateTest<OrdinalReading> {
  let matches_ordinal = |&(_, number, class, weekday, clock, actual): &OrdinalReading| {
    let Some(day) = clock else { return false };
    actual == clock
      && day.year_flags() == class
      && day.weekday() == weekday
      && day.ordinal() == number
      && (number != 4 || day.iso_week().week() == 1)
  };
  for (year, flags, first_weekday, ..) in YEAR_CLASSES {
    let mut expected_weekday = first_weekday;
    for ordinal in 1..=flags.ndays() {
      let original = NaiveDate::from_yo_opt(year, ordinal);
      let rebuilt = original.and_then(|calendar| NaiveDate::from_mdf(calendar.year(), calendar.mdf()));
      strict_test_support::ensure_that(
        (year, ordinal, flags, expected_weekday, original, rebuilt),
        "month, day, ordinal, weekday and January 4's ISO week agree in all fourteen year classes",
        matches_ordinal,
      )
      .map(drop)?;
      expected_weekday = expected_weekday.succ();
    }
  }
  Ok(())
}

#[test]
#[cfg(feature = "rkyv-validation")]
fn test_rkyv_validation() -> Result<(), ArchiveFailure<NaiveDate, 2>> {
  check_archives([NaiveDate::MIN, NaiveDate::MAX], PartialEq::eq).map(drop)
}

/// An ordinal with the same low bits as day 60, but outside every supported year.
const OVERSIZED_ORDINAL: u32 = 0x1000_003c;

/// Count ordinary and leap days in years 1 through the supplied positive year, inclusive.
const fn gregorian_days_through(year: i32) -> i32 {
  year
    .saturating_mul(365)
    .saturating_add(year.div_euclid(4))
    .saturating_sub(year.div_euclid(100))
    .saturating_add(year.div_euclid(400))
}

/// Distance from January 1 in year zero to December 31 of the last supported year.
const MAX_DAYS_FROM_YEAR_0: i32 = gregorian_days_through(MAX_YEAR).saturating_add(365);

/// Distance to January 1 of the first supported year. Gregorian leap divisibility is symmetric
/// around zero.
const MIN_DAYS_FROM_YEAR_0: i32 = gregorian_days_through(MIN_YEAR.saturating_neg()).saturating_neg();

/// The full calendar span in seconds fits in 44 bits, including a final leap second.
const MAX_BITS: usize = 44;
