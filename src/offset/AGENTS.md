<!-- Do not edit; generated file. -->

# src/offset — time zones and the local↔instant mapping

Owns the `TimeZone` and `Offset` traits, the `MappedLocalTime` result type, and the three concrete zones: `Utc`, `FixedOffset`, and `Local`. `src/offset.rs` holds the traits and the primary `DateTime` constructors; `fixed.rs`/`utc.rs` are the two trivial zones; `local/` is the large platform-specific machinery.

## `MappedLocalTime` is the core abstraction

`MappedLocalTime<T>` represents a single result, a fold with two results ordered earliest first, or a gap or lookup failure with no result. Call `.unique()` to preserve both candidates on failure, `.single()` to express all nonunique mappings as `None`, and `.earliest()` or `.latest()` to choose a side of a fold. The JavaScript host chooses its own side during local timezone transitions. Its offset can also be unavailable.

## The three zones

- `Utc` (`utc.rs`) has zero offset and a unique timezone mapping. With the `now` feature, `Utc::try_now()` acquires a native sample through `strict_system_clock::now()` or reads `js_sys::Date` on JavaScript WebAssembly targets with `wasmbind`. `ClockError` distinguishes acquisition and calendar conversion failures. `Local::try_now()` also reports the UTC sample and offset lookup if local rules cannot resolve it.
- `FixedOffset` (`fixed.rs`) stores a single `local_minus_utc: i32` limited to **±23:59:59** (`-86_400 < secs < 86_400`). Staying strictly within one day is a load-bearing invariant: it lets the `DateTime`/`Naive*` layers assume a local wall-clock is never more than a day from UTC. Mappings are always `Single`.
- `Local` (`local.rs`) is a ZST that defers to a platform `inner` module chosen by `cfg`. All the real complexity is there.

## Inside `local/`

`Local` selects one `inner` implementation by target:

- `unix.rs` caches the parsed zone per thread. It checks the complete `TZ` setting or the modification time of `/etc/localtime` after one second, on a backwards clock adjustment, or when a clock sample is unavailable. Missing file metadata triggers a reload. If the selected rules cannot be read, it tries the OS timezone name through `iana-time-zone` and then uses UTC.
- `windows.rs` reads annual rules through `strict_windows::time_zone::time_zone_for_year`. Chrono interprets the transition dates and resolves local gaps and folds. Its native unit test compares hourly UTC results with `strict_windows::time_zone::local_time_to_utc`.
- A wasm (`js_sys::Date`) path and a plain-UTC fallback round out the `cfg` matrix.

`local/tz_info/` reads the system zone database directly using code derived from `tz-rs`. Its `parser.rs` decodes the 32-bit and 64-bit sections of `TZif` v1/v2/v3. `rule.rs` interprets POSIX `TZ` strings and recurring daylight-saving transitions. `timezone.rs` validates the transition table, applies leap corrections, and resolves historical offsets. `local/tz_data.rs` reads the bundled `tzdata` format on Android and OpenHarmony.

## Consumers and conventions

`TimeZone::resolve_local_datetime` takes a `NaiveDateTime` by value and returns `MappedLocalTime` for wall-clock gaps and folds. At a known UTC instant, `offset_from_utc_datetime`, `resolve_utc_datetime`, and `DateTime::with_timezone` return a `Result` with the zone's `OffsetError`. Fixed offsets and UTC use `Infallible`. System-local conversions return `LocalOffsetError` with the requested instant and the platform lookup result. For Unix timestamp constructors, `Ok(None)` denotes an invalid calendar input and `Err` denotes an unavailable offset. Every signed nanosecond count fits the calendar.

Use `NaiveDate` for date-only values. Attach a clock reading before resolving it through a timezone. Preserve the real `TZif` fixtures in `tz_info` when changing the parser.
