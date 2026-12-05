# bench — Criterion benchmarks (standalone `benches` crate)

The unpublished `benches` package uses the `2024` edition and depends on `chrono` through `..`. The root workspace excludes this package to keep Criterion's dependencies in the benchmark build. Both Criterion targets under `benches/` use `harness = false`.
