## Inside `local/`

`Local` selects one `inner` implementation by target:

- `unix.rs` caches the parsed zone per thread. It checks the complete `TZ` setting or the modification time of `/etc/localtime` after one second, on a backwards clock adjustment, or when a clock sample is unavailable. Missing file metadata triggers a reload. If the selected rules cannot be read, it tries the OS timezone name through `iana-time-zone` and then uses UTC.
- `windows.rs` reads annual rules through `strict_windows::time_zone::time_zone_for_year`. Chrono interprets the transition dates and resolves local gaps and folds. Its native unit test compares hourly UTC results with `strict_windows::time_zone::local_time_to_utc`.
- A wasm (`js_sys::Date`) path and a plain-UTC fallback round out the `cfg` matrix.

`local/tz_info/` reads the system zone database directly using code derived from `tz-rs`. Its `parser.rs` decodes the 32-bit and 64-bit sections of `TZif` v1/v2/v3. `rule.rs` interprets POSIX `TZ` strings and recurring daylight-saving transitions. `timezone.rs` validates the transition table, applies leap corrections, and resolves historical offsets. `local/tz_data.rs` reads the bundled `tzdata` format on Android and OpenHarmony.
