## Workspace scope

The `chrono` library and `stask` inherit the workspace Rust and Clippy lints. The repository stage is declared in `template.config.toml`. The archive profiles exercise the selector-free `rkyv` integration and each supported pointer width.

Preserve the library's public time and calendar semantics, feature gates, archive formats, and `no_std` builds during remediation. Use concrete assertion failures in native and WebAssembly clock tests. The benchmark, fuzz, core-only smoke-test, and Linux `defmt` test packages are standalone consumers excluded by the root manifest.
