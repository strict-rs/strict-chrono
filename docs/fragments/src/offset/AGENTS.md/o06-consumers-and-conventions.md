## Consumers and conventions

`TimeZone::resolve_local_datetime` takes a `NaiveDateTime` by value and returns `MappedLocalTime` for wall-clock gaps and folds. At a known UTC instant, `offset_from_utc_datetime`, `resolve_utc_datetime`, and `DateTime::with_timezone` return a `Result` with the zone's `OffsetError`. Fixed offsets and UTC use `Infallible`. System-local conversions return `LocalOffsetError` with the requested instant and the platform lookup result. For Unix timestamp constructors, `Ok(None)` denotes an invalid calendar input and `Err` denotes an unavailable offset. Every signed nanosecond count fits the calendar.

Use `NaiveDate` for date-only values. Attach a clock reading before resolving it through a timezone. Preserve the real `TZif` fixtures in `tz_info` when changing the parser.
