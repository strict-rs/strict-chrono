<!-- Do not edit; generated file. -->

# src/datetime — `DateTime<Tz>`

`src/datetime.rs` defines `DateTime<Tz: TimeZone>`. Its submodules in `src/datetime/` own the platform clock conversions, the feature-gated serde integration, and the corresponding tests.

## Core representation, and what follows from it

`DateTime<Tz>` holds exactly two fields: `datetime: NaiveDateTime` — **always in UTC** — and `offset: Tz::Offset`. No `Tz` value is stored, only its `Offset`, so the timezone object is reconstructed on demand via `TimeZone::from_offset`, and `Tz` never gates `Copy`/`Send`. The offset never changes the stored instant; it only derives the local wall-clock view, computed on demand as `datetime + offset.fix()`.

Two consequences drive most of the surprises here:

- **Equality, ordering, and hashing use the UTC instant only** — the offset is deliberately ignored. `PartialEq`/`PartialOrd` are cross-`Tz` (`DateTime<Tz>` vs `DateTime<Tz2>`) and compare `self.datetime` alone, so two values with different offsets but the same instant are `==` and hash-equal. Tests that also need to assert the offset compare it separately (a `norm()` helper).
- A fixed offset can place the local reading outside the public `NaiveDateTime` range at either UTC endpoint. Calendar field accessors, RFC writers, and the serde serializer can read the private buffer provided by `overflowing_naive_local()`. `naive_local()` and `date_naive()` return `None` at that boundary.

## Calendar arithmetic and bounds

The arithmetic operators for signed and standard durations, months, days, and fixed displacements return `Option<DateTime<Tz>>`. Use the returned value to chain checked shifts. `signed_duration_since` returns a `TimeDelta` across the full calendar range. A fixed displacement shifts the stored UTC instant and preserves its timezone offset. A duration shift resolves the destination offset for the new UTC instant. A month or day shift resolves the destination wall time and returns `None` for a gap or fold.

The private `map_local` helper applies `Datelike` and `Timelike` setters to `overflowing_naive_local()`. It passes the changed reading to `timezone().resolve_local_datetime(..).single()` and checks the result against `MIN_UTC..=MAX_UTC`. The setter returns `None` for a gap, fold, or out-of-range result.

Subtlety to preserve: `checked_add_months`/`checked_add_days` (and the `sub` forms) intentionally exploit the `Months(0)`/`Days(0)` fast paths in `NaiveDate`, which skip validation, so a zero-length add can return `Some` even when the local datetime is out of range. `checked_add_days` additionally short-circuits `Days::new(0) => Some(self)`.

## Constructors, timestamps, parsing

- `DateTime::from_naive_utc_and_offset` combines a UTC calendar reading with its known offset. `DateTime::from_naive_local_and_offset` accepts a wall-clock reading and returns `None` when subtracting the offset would exceed the UTC calendar range. `TimeZone::resolve_local_datetime` looks up the offset from the timezone's rules.
- The `DateTime<Utc>` Unix constructors are constant functions. Seconds, milliseconds and microseconds can exceed the supported calendar and return `Option`. Every `i64` nanosecond count fits. `NaiveDate` owns the Gregorian epoch-day conversion, and `NaiveTime` splits a signed second count at midnight.
- `timestamp_nanos_opt` returns `None` when the timestamp in nanoseconds falls outside `i64`. For negative timestamps it combines the fractional part with the following whole second to preserve the lower boundary. Subsecond accessors can exceed their nominal maxima during a leap second (`secs % 60 == 59`).
- `DateTime<FixedOffset>` requires an offset when parsing RFC 2822, RFC 3339 or a caller-supplied pattern. `FromStr` for `DateTime<Utc>` and `DateTime<Local>` accepts relaxed RFC 3339, parses the fixed offset and converts the instant. The local conversion returns `ZonedParseError::Offset` with the UTC instant and system-zone error if its offset lookup fails.

## serde (`serde.rs`, feature `serde`)

The default `Serialize` writes an RFC 3339 string with `SecondsFormat::AutoSi` and `use_z = true`. The string visitor parses a `DateTime<FixedOffset>`, which the UTC and local deserializers then convert to their requested zone. The integer adapters at `crate::serde` support `ts_seconds`, `ts_milliseconds`, `ts_microseconds`, and `ts_nanoseconds` on `DateTime<Utc>`. Their `_option` variants support `Option<DateTime<Utc>>` via `#[serde(with = "...")]`. The nanosecond serializer returns an error when the timestamp exceeds the signed 64-bit range.

## Tests and cross-directory dependencies

Calendar arithmetic and parser tests share the crate's `DstTester` fixture. Its UTC+9/UTC+8 rules provide two distinct UTC instants at a fold and no matching instant at a gap. Check the actual offset when instant equality alone would miss it. Clock conversion tests cover both sides of the Unix epoch, the platform's precision, and the original sample on failure.

This directory consumes the other three: UTC storage and offset/arithmetic math bottom out in `../naive` (`NaiveDateTime::{MIN, MAX, checked_add_offset, overflowing_add_offset, …}`); timezone resolution comes from `../offset` (`TimeZone`, `Offset::fix`, `LocalResult`); formatting and parsing delegate to `../format` (`Parsed`, `parse*`, `write_rfc2822`/`write_rfc3339`, `DelayedFormat`, `StrftimeItems`). See those directories' `AGENTS.md` for their internals rather than duplicating them here.
