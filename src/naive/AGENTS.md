<!-- Do not edit; generated file. -->

# src/naive — timezone-naive date and time types

`src/naive.rs` exports `NaiveDate`, `NaiveTime`, `NaiveDateTime`, `IsoWeek`, `NaiveWeek`, and `Days`. The date, time, datetime, and ISO week implementations live in `date.rs`, `time.rs`, `datetime.rs`, and `isoweek.rs` under `src/naive/`. `internals.rs` owns the packed calendar fields.

## The packed representations (the load-bearing detail)

Every naive type is a tightly bit-packed integer, and `internals.rs` owns the shared machinery. Understand this before touching anything in `date/` or `isoweek.rs`:

- `NaiveDate` is a single `NonZeroI32` named `yof`, laid out as `(year << 13) | (ordinal << 4) | flags` — year, day-of-year (1..=366), then a 4-bit `YearFlags`. So a `NaiveDate` is 4 bytes and, thanks to the `NonZero` niche, `Option<NaiveDate>` is also 4 bytes. The masks and bounds are the consts near the bottom of `date.rs`: `ORDINAL_MASK`, `LEAP_YEAR_MASK` (`0b1000`), `OL_MASK`, `MAX_OL` (`366 << 4`), `WEEKDAY_FLAGS_MASK` (`0b111`), `YEAR_FLAGS_MASK`, and `MIN_YEAR`/`MAX_YEAR` (one inside the capacity of `i32 >> 13`).
- `YearFlags(u8)` in `internals.rs` stores the common-year bit in bit 3 and the preceding December 31 weekday in the low three bits. `YEAR_TO_FLAGS` is built at compile time from the Gregorian leap-year rule and the weekday of January 1 in year zero. Runtime lookup uses the year modulo 400. The 14 possible classes determine February's length and the number of ISO weeks.
- `Mdf(u32)` retains the month, day, and year flags until `MDL_TO_OL` validates their ordinal. This lets the setter paths represent combinations such as February 30 before final validation. The inverse conversion starts with a valid ordinal, reads `OL_TO_MDL` through November, and computes a December day from the length of its year.
- `IsoWeek` (`isoweek.rs`) packs `(year << 10) | (week << 4) | flags` into an `i32` and deliberately allows a wider year range than `NaiveDate`, because the ISO-week year of the first/last representable days differs from the calendar year.

## Range, sentinels, and the out-of-range buffer

`NaiveDate` spans about ±262,143 years. `MIN_YEAR`/`MAX_YEAR` sit one year inside the raw capacity on purpose: the extra headroom holds `NaiveDate::BEFORE_MIN` and `AFTER_MAX`, which `NaiveDateTime::overflowing_add/sub_offset` fall back to. This is the naive-layer half of the `DateTime::overflowing_naive_local` trick — an out-of-range local value can exist transiently but must never be handed to a user.

## Leap seconds live in `NaiveTime`

`NaiveTime { secs: u32, frac: u32 }` stores seconds-from-midnight (`0..86_400`) and a nanosecond `frac`. A leap second is `frac >= 1_000_000_000`, accepted only when `secs % 60 == 59`; `frac` may reach `2_000_000_000`. `second()` returns 59 during a leap second (formatting reconstructs `60`). Arithmetic wraps within a day and *ignores* whole days: `overflowing_add_signed`/`overflowing_sub_signed` return `(NaiveTime, i64)` where the `i64` is the day-carry in seconds, and `overflowing_add/sub_offset` return `(NaiveTime, i32)` day-carry — this is how `NaiveDateTime` and `DateTime` push the carry into the date while preserving leap seconds.

## `NaiveDateTime` and the rest of the module

`NaiveDateTime { date, time }` delegates `Datelike` and `Timelike` to its components. Its checked offset shifts preserve leap seconds. Use `.and_utc()` for Unix timestamp conversions. A `NaiveWeek` has a date within the week and a chosen starting weekday. Its checked accessors return each representable endpoint independently. Equality and hashing use the mathematical first day even when it precedes `NaiveDate::MIN`. `Days` counts whole calendar days.

serde: `naive::serde` re-exports `ts_seconds`/`ts_milliseconds`/`ts_microseconds`/`ts_nanoseconds` (and `_option` variants) for `NaiveDateTime`. These are **distinct** from the identically named adapters under `crate::serde`, which target `DateTime<Utc>`; don't conflate them.

## Calendar representation

The packed-calendar and date tests share 14 reference years covering every dominical class. Their expected packed bits, January 1 weekday, February length and ISO week count are independent of the generated cycle table.
