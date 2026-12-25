## Workspace scope

The library, tests, benchmarks, and fuzz targets use Rust 2024 with Rust `1.100` or newer. Preserve the upstream crate attributes, `no_std` support, and native test style. The independent `stask` workspace owns its strict lints and extension registration test. Changes to product features must leave the runner usable.

Keep the unpublished `chrono-rkyv-migrate` workspace on Rust 2021 for the frozen `rkyv` `0.7` derives. Test each legacy width and byte order separately, plus the builds without a selected format and with only `cli`. The archive converter owns its dependencies and fixtures.
