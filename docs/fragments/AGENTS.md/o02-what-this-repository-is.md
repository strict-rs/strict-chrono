## What this repository is

The `upgrade` branch of `strict-chrono` publishes the upstream-compatible `chrono` library to `cargo-upgrade`. Preserve `DateTime<Tz>`, the separate naive types, and the `Option` and `MappedLocalTime` results for invalid or ambiguous dates. `Local` reads timezone rules from the operating system. Keep the [upstream maintenance notice](https://github.com/chronotope/chrono/issues/1768) visible in the README and crate documentation.
