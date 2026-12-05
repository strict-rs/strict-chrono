## The three zones

- `Utc` (`utc.rs`) has zero offset and a unique timezone mapping. With the `now` feature, `Utc::try_now()` acquires a native sample through `strict_system_clock::now()` or reads `js_sys::Date` on JavaScript WebAssembly targets with `wasmbind`. `ClockError` distinguishes acquisition and calendar conversion failures. `Local::try_now()` also reports the UTC sample and offset lookup if local rules cannot resolve it.
- `FixedOffset` (`fixed.rs`) stores a single `local_minus_utc: i32` limited to **±23:59:59** (`-86_400 < secs < 86_400`). Staying strictly within one day is a load-bearing invariant: it lets the `DateTime`/`Naive*` layers assume a local wall-clock is never more than a day from UTC. Mappings are always `Single`.
- `Local` (`local.rs`) is a ZST that defers to a platform `inner` module chosen by `cfg`. All the real complexity is there.
