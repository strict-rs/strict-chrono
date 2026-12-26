<!-- Do not edit; generated file. -->

# tests — cross-checked integration tests and tzdata fixtures

Each Cargo integration-test target here is narrowly `#[cfg]`-gated so it only compiles where it can actually run, and two of them validate chrono against an external oracle rather than hardcoded expectations.

## Integration-test targets

- `dateutils.rs` compares `Local` to GNU `date` on Unix with `clock` and `std`. Try `/usr/bin/gnudate` before `/usr/bin/date`, or only `/opt/freeware/bin/date` on AIX. Check the executable's identity because other implementations can normalize a nonexistent wall time. Use the C locale and skip only if no listed path exists. Sample every hour through the following January 1, join all workers, and propagate any failed comparison. Accept either valid offset during a fold. Require exit code `1` and empty stdout for a gap. On Linux, compare the supported formatting directives byte for byte.
- `wasm.rs` — `#![cfg(all(target_family = "wasm", feature = "wasmbind", feature = "clock", not(any(target_os = "emscripten", target_os = "wasi"))))]`. `#[wasm_bindgen_test]` cases comparing `Utc::now`/`Local::now` and `js_sys::Date` round-trips against the `TZ`/`NOW` env vars the runner sets (the file header documents the `wasm-pack test --node` invocation). The `TZ` match is a closed set — an unrecognized value panics deliberately.
- `win_bindings.rs` regenerates `src/offset/local/win_bindings.rs` with `windows_bindgen::bindgen` and the nightly Rustfmt component. The test compares the generated file with the checked-in bindings after normalizing CRLF. Preserve the four function filters and regenerate the bindings through this test. Review any change to the native signatures before accepting new output.

## tzdata fixtures (not test code)

`tests/android/tzdata` and `tests/ohos/tzdata` are **binary ZoneInfoDb files**, not integration tests. No `tests/*.rs` references them. They are opened by relative path (`./tests/android/tzdata`, `./tests/ohos/tzdata`) from the `#[cfg(test)]` unit tests inside `../src/offset/local/tz_data.rs`, so those unit tests only pass when the working directory is the crate root. See `../src/offset/AGENTS.md` for the Android/OpenHarmony tzdata parser they cover.

## Style

Keep the native `#[test]` and `#[wasm_bindgen_test]` style on the upgrade branch. Preserve upstream assertions and the public library's independence from private test tooling.
