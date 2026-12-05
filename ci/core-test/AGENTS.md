<!-- Do not edit; generated file. -->

# ci/core-test — `#![no_std]` compile-smoke crate

`core-test` is a standalone Rust 2024 package. It depends on the local `chrono` with `default-features = false, features = ["serde"]`. Its optional `alloc` feature forwards to `chrono/alloc`.

`src/lib.rs` declares `#![no_std]`. Its `create_time()` returns the UTC constructor's `MappedLocalTime<DateTime<Utc>>`. Building for a bare-metal target checks that this configuration works with `core`.

As the `ci/` path implies, this is driven from CI, not from the `just` command surface. It is upstream chrono's CI helper, kept mergeable — keep it minimal and `no_std`; do not add `std`-dependent code or convert it to strict conventions.
