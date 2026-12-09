<!-- Do not edit; generated file. -->

# tests — cross-checked integration tests and tzdata fixtures

Each Cargo integration-test target here is narrowly `#[cfg]`-gated so it only compiles where it can actually run, and two of them validate chrono against an external oracle rather than hardcoded expectations.

## Integration-test targets

- `dateutils.rs` — `#![cfg(all(unix, feature = "clock", feature = "std"))]`. Cross-checks `Local` against GNU `date`. `DATE_PATHS` tries `/usr/bin/gnudate`, then `/usr/bin/date`, or only `/opt/freeware/bin/date` on AIX. The selected command must identify itself as GNU coreutils, because uutils `date` accepts wall times inside a DST gap. `try_verify_against_date_command` spawns threads that walk every hour across a set of sampled years and tolerates DST ambiguity — a `MappedLocalTime::Ambiguous` result accepts either wall-clock string, `None` expects a failed command with empty stdout. `try_verify_against_date_command_format` (Linux-only) asserts a long `%`-spec string matches `date` byte-for-byte; its doc comments record which specifiers are excluded because they are locale-dependent. Both run the command in the C locale and skip when no listed path exists.
- `wasm.rs` checks JavaScript date conversions and local timezone behavior on JavaScript WebAssembly targets with `clock` and `wasmbind`. Its wall-clock comparison uses host Unix seconds in `NOW` and the expected host offset in `TZ`. `clock_wasm.rs` also checks invalid JavaScript dates, calendar endpoints, and millisecond precision.
- `defmt/` is a standalone Linux host test that uses GNU Binutils (`ld.bfd`). Run `cargo test --manifest-path tests/defmt/Cargo.toml` from the repository root. The fixture emits frames through `defmt-stdout`, and the stock decoder reads the messages using the executable's own format table. This checks owned literal and whitespace payloads, directive tags, signed ISO dates, wide day counts, and reported errors.

Both WebAssembly targets run as named `bun:test` cases. Install `wasm-bindgen-test-runner` from the same Bun branch as the bindings in `Cargo.toml`, then run the suites from the repository root with Bun on `PATH`.

```bash
cargo install --git https://github.com/strict-rs/wasm-bindgen.git --branch bun --bin wasm-bindgen-test-runner wasm-bindgen-cli
TZ=UTC NOW=$(date -u +%s) bun run cargo test --target wasm32-unknown-unknown --features wasmbind --test wasm --test clock_wasm
```

## tzdata fixtures (not test code)

`tests/android/tzdata` and `tests/ohos/tzdata` are **binary ZoneInfoDb files**, not integration tests. No `tests/*.rs` references them. They are opened by relative path (`./tests/android/tzdata`, `./tests/ohos/tzdata`) from the `#[cfg(test)]` unit tests inside `../src/offset/local/tz_data.rs`, so those unit tests only pass when the working directory is the crate root. See `../src/offset/AGENTS.md` for the Android/OpenHarmony tzdata parser they cover.

## Assertions

Use the workspace's typed assertions. Retain the original platform sample, conversion result, and underlying error when checking a failed clock conversion. Keep platform-specific cases gated by the platform's capabilities.
