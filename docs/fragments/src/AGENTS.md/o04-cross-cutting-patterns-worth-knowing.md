## Cross-cutting patterns worth knowing

- The `try_opt!` macro propagates `None` from constant constructors. `wide_i32` and `narrow_i32` provide lossless widening and checked narrowing during constant evaluation.
- **Leap seconds** are represented uniformly as a nanosecond field ≥ 1e9 (only when `secs % 60 == 59`); the details live in `naive/` and `format/`.
- **The out-of-range buffer.** `NaiveDate` reserves one year of headroom (`BEFORE_MIN`/`AFTER_MAX`) so a local time just outside the representable range can exist transiently during offset math without panicking; `DateTime::overflowing_naive_local` and `NaiveDateTime::overflowing_*_offset` rely on it. Never expose such a value.
- **Feature gating.** `alloc` unlocks string formatting, `std` adds OS/`SystemTime` interop, and `clock` enables `Local`. The selector-free `rkyv` feature gates archive derives and the public archived-type façade. Each of `rkyv-16`, `rkyv-32`, and `rkyv-64` enables one mutually exclusive pointer width. `rkyv-validation` enables `rkyv` with `bytecheck`. Optional integrations (`serde`, `rkyv`, `arbitrary`, `defmt`) remain mirrored per type.
