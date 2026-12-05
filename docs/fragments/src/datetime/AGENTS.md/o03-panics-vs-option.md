## Calendar arithmetic and bounds

The arithmetic operators for signed and standard durations, months, days, and fixed displacements return `Option<DateTime<Tz>>`. Use the returned value to chain checked shifts. `signed_duration_since` returns a `TimeDelta` across the full calendar range. A fixed displacement shifts the stored UTC instant and preserves its timezone offset. A duration shift resolves the destination offset for the new UTC instant. A month or day shift resolves the destination wall time and returns `None` for a gap or fold.

The private `map_local` helper applies `Datelike` and `Timelike` setters to `overflowing_naive_local()`. It passes the changed reading to `timezone().resolve_local_datetime(..).single()` and checks the result against `MIN_UTC..=MAX_UTC`. The setter returns `None` for a gap, fold, or out-of-range result.

Subtlety to preserve: `checked_add_months`/`checked_add_days` (and the `sub` forms) intentionally exploit the `Months(0)`/`Days(0)` fast paths in `NaiveDate`, which skip validation, so a zero-length add can return `Some` even when the local datetime is out of range. `checked_add_days` additionally short-circuits `Days::new(0) => Some(self)`.
