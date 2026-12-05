<!-- Do not edit; generated file. -->

# src/ — crate root and shared primitives

`lib.rs` owns feature gating, the public re-exports, and the `prelude`. The crate uses `no_std` when neither `std` nor `test` is active.

## Where the big subsystems live — see the child guides

The four subsystems each have their own `AGENTS.md`; consult those rather than duplicating their internals here:

- `datetime/` — `DateTime<Tz>`, the timezone-aware instant. See `datetime/AGENTS.md`.
- `format/` — the shared `strftime` parse/format engine (`Item`, `StrftimeItems`, `Parsed`). See `format/AGENTS.md`.
- `naive/` — the timezone-naive types and their bit-packed representation. See `naive/AGENTS.md`.
- `offset/` — the `TimeZone`/`Offset` traits, `MappedLocalTime`, and `Utc`/`FixedOffset`/`Local`. See `offset/AGENTS.md`.

## The rest of the top level

- `time_delta.rs` owns `TimeDelta`, also exported as `Duration`. It stores floor seconds in `i64` and a nonnegative nanosecond fraction in `i32`. Its symmetric range of ±`i64::MAX` milliseconds makes `abs()` and negation infallible. Constructors from weeks through milliseconds use `try_*` and return `Option<TimeDelta>`. Every `i64` microsecond or nanosecond count fits. Addition, subtraction, scalar multiplication, division, and iterator sums return `Option<TimeDelta>` for operations that can overflow or divide by zero.
- `traits.rs` — the `Datelike` and `Timelike` field-accessor traits. The doc-comment warnings matter: chaining two `with_*` calls can fail on a non-existent intermediate value, so callers should reconstruct via `NaiveDate` instead.
- `month.rs` / `weekday.rs` / `weekday_set.rs` — `Month`/`Months`, `Weekday`, and `WeekdaySet`. `Month` is stored zero-indexed but its public API is 1-indexed. `Weekday` intentionally implements neither `PartialOrd` nor `Ord` (the "first" day depends on context — use the `*_from_monday`/`*_from_sunday` methods). `WeekdaySet` is a `u8` bitmask with the invariant that its 8th bit is always 0.
- `round.rs` — the `SubsecRound` and `DurationRound` extension traits plus `RoundingError`.

## Cross-cutting patterns worth knowing

- The `try_opt!` macro propagates `None` from constant constructors. `wide_i32` and `narrow_i32` provide lossless widening and checked narrowing during constant evaluation.
- **Leap seconds** are represented uniformly as a nanosecond field ≥ 1e9 (only when `secs % 60 == 59`); the details live in `naive/` and `format/`.
- **The out-of-range buffer.** `NaiveDate` reserves one year of headroom (`BEFORE_MIN`/`AFTER_MAX`) so a local time just outside the representable range can exist transiently during offset math without panicking; `DateTime::overflowing_naive_local` and `NaiveDateTime::overflowing_*_offset` rely on it. Never expose such a value.
- **Feature gating.** `alloc` unlocks string formatting, `std` adds OS/`SystemTime` interop, and `clock` enables `Local`. The selector-free `rkyv` feature gates archive derives and the public archived-type façade. Each of `rkyv-16`, `rkyv-32`, and `rkyv-64` enables one mutually exclusive pointer width. `rkyv-validation` enables `rkyv` with `bytecheck`. Optional integrations (`serde`, `rkyv`, `arbitrary`, `defmt`) remain mirrored per type.
