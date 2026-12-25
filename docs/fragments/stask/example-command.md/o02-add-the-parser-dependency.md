## Add the parser dependency

Extend `[dependencies]` in the independent `stask/Cargo.toml`. Keep `publish = false`. Match the `bpaf` and `template-core` sources used by `template-stask` so the parser and handler share types. Check each provider on its declared index before refreshing `stask/Cargo.lock`. The runner uses strict sources at every product stage. During initial publication, a compatible upgrade provider can supply a package that has no strict release yet.

```toml
[dependencies]
bpaf = { version = "0.10.1", registry = "cargo-strict", default-features = false }
template-core = { version = "0.17.1", registry = "cargo-strict" }
template-stask = { version = "0.17.1", registry = "cargo-strict" }
thiserror = { version = "2.1.2", registry = "cargo-upgrade" }
```

Once the strict `thiserror` runtime and its exact derive are published, select `cargo-strict` for the next update. Redirect incoming crates.io and legacy requests to that pair, remove any redirect back to the same registry, and refresh the runner lock.
