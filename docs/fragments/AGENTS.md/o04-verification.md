## Verification

- Run `just fmt`, `just check`, `just lint stask`, and `just test-all`. Run product feature selections at the product root. Exercise `rkyv` with no width selector and with each supported width, one at a time.
- Run `cargo check --manifest-path bench/Cargo.toml --benches --all-features` and `cargo check --manifest-path fuzz/Cargo.toml --all-targets`. Build `ci/core-test` with and without `alloc` on a bare-metal target.
- Run `cargo test --manifest-path chrono-rkyv-migrate/Cargo.toml` for the default `legacy-32-le` format. Use `--no-default-features --features cli,legacy-64-be` to select a different source format. Check the fixture conversions, byte order, idempotence, and failure paths.
- Keep product resolution separate from the private workspaces. The product ignores its root lock. Each private workspace resolves from its own manifest and uses its own lock.
