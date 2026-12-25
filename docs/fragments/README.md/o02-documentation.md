## Documentation

Use `chrono = { version = "0.5", registry = "cargo-strict" }` for this checked API. Run `cargo doc --no-deps --open` to read the documentation for your checkout. Use `Utc::try_now()` and `Local::try_now()` to keep clock errors distinct from calendar conversion failures.
