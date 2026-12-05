## `NaiveDateTime` and the rest of the module

`NaiveDateTime { date, time }` delegates `Datelike` and `Timelike` to its components. Its checked offset shifts preserve leap seconds. Use `.and_utc()` for Unix timestamp conversions. A `NaiveWeek` has a date within the week and a chosen starting weekday. Its checked accessors return each representable endpoint independently. Equality and hashing use the mathematical first day even when it precedes `NaiveDate::MIN`. `Days` counts whole calendar days.

serde: `naive::serde` re-exports `ts_seconds`/`ts_milliseconds`/`ts_microseconds`/`ts_nanoseconds` (and `_option` variants) for `NaiveDateTime`. These are **distinct** from the identically named adapters under `crate::serde`, which target `DateTime<Utc>`; don't conflate them.
