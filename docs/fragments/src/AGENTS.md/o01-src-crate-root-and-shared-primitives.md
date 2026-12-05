# src/ — crate root and shared primitives

`lib.rs` owns feature gating, the public re-exports, and the `prelude`. The crate uses `no_std` when neither `std` nor `test` is active.
