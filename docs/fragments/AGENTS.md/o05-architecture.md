## Architecture

The public API is re-exported from `src/lib.rs`, which also owns feature gating and the `prelude`. The modules underneath:

- `time_delta.rs` — `TimeDelta` (exported also as `Duration`), the signed, "accurate" span type measured in seconds + nanoseconds; `OutOfRangeError` for `std::time::Duration` conversions.
- `src/datetime.rs` defines the timezone-aware `DateTime<Tz>`. The `datetime/` submodules own its clock conversions, serialization, and tests.
- `src/naive.rs` exports the timezone-naive types. Their implementations live in `naive/date.rs`, `naive/time.rs`, `naive/datetime.rs`, and `naive/isoweek.rs`. `naive/internals.rs` owns the packed Gregorian representation and lookup tables.
- `src/offset.rs` defines `TimeZone`, `Offset`, and `MappedLocalTime`. Its submodules implement `Utc`, `FixedOffset`, and `Local`. The Unix implementation reads the system timezone database. The Windows implementation obtains annual timezone rules from `strict-windows` and resolves offsets in Chrono's calendar.
- `format/` — parsing and formatting. `strftime.rs` lexes a format string into `Item`s (`StrftimeItems`), `formatting.rs` renders, `parse.rs` + `scan.rs` parse, `parsed.rs` is `Parsed` (the accumulator a parse fills and then resolves into concrete date/time types), and `locales.rs` backs the `unstable-locales` `_localized` methods.
- Field access goes through the `Datelike` and `Timelike` traits in `traits.rs`. `weekday.rs`, `weekday_set.rs`, and `month.rs` define weekdays, weekday sets, and months. `round.rs` implements rounding and truncation.
- `serde`/`rkyv`/`defmt`/`arbitrary` integration is feature-gated at the crate root. The base `rkyv` feature owns the complete archived-type façade; `rkyv-16`/`rkyv-32`/`rkyv-64` select one mutually exclusive archived pointer width and imply the base integration, while `rkyv-validation` implies the base integration plus `bytecheck`.

`tests/dateutils.rs` cross-checks formatting and parsing against the system `date` command on Unix. `tests/wasm.rs` targets `wasm-bindgen`. `bench/` holds benchmarks behind the internal `__internal_bench` feature and `fuzz/` holds fuzz targets.

Feature flags: defaults are `clock`, `std`, `oldtime`, `wasmbind`; `std` is a superset of `alloc` and `clock` a superset of `now`; `oldtime` is now a no-op. `rkyv` is a selector-free integration feature with rkyv's 32-bit fallback. Only `rkyv-16`, `rkyv-32`, and `rkyv-64` are mutually exclusive with one another.
