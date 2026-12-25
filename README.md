<!-- Do not edit; generated file. -->

[Chrono][docsrs]: Timezone-aware date and time handling
========================================

> [!WARNING]
> The upstream maintainers have deprecated Chrono and ended maintenance. They have also ended timezone database updates for `chrono-tz` and recommend [jiff](https://crates.io/crates/jiff) or [time](https://crates.io/crates/time). See [chronotope/chrono#1768](https://github.com/chronotope/chrono/issues/1768) and [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) for details.

This fork publishes the upstream-compatible `chrono` library to `cargo-upgrade`. The badges below link to upstream resources.

[![Chrono GitHub Actions][gh-image]][gh-checks]
[![Chrono on crates.io][cratesio-image]][cratesio]
[![Chrono on docs.rs][docsrs-image]][docsrs]
[![Chat][discord-image]][discord]
[![codecov.io][codecov-img]][codecov-link]

[gh-image]: https://github.com/chronotope/chrono/actions/workflows/test.yml/badge.svg?branch=main
[gh-checks]: https://github.com/chronotope/chrono/actions/workflows/test.yml?query=branch%3Amain
[cratesio-image]: https://img.shields.io/crates/v/chrono.svg
[cratesio]: https://crates.io/crates/chrono
[docsrs-image]: https://docs.rs/chrono/badge.svg
[docsrs]: https://docs.rs/chrono
[discord-image]: https://img.shields.io/discord/976380008299917365?logo=discord
[discord]: https://discord.gg/sXpav4PS7M
[codecov-img]: https://img.shields.io/codecov/c/github/chronotope/chrono?logo=codecov
[codecov-link]: https://codecov.io/gh/chronotope/chrono

Chrono aims to provide all functionality needed to do correct operations on dates and times in the
[proleptic Gregorian calendar](https://en.wikipedia.org/wiki/Proleptic_Gregorian_calendar):

* The [`DateTime`](https://docs.rs/chrono/latest/chrono/struct.DateTime.html) type is timezone-aware
  by default, with separate timezone-naive types.
* Operations that may produce an invalid or ambiguous date and time return `Option` or
  [`MappedLocalTime`](https://docs.rs/chrono/latest/chrono/offset/enum.MappedLocalTime.html).
* Configurable parsing and formatting with an `strftime` inspired date and time formatting syntax.
* The [`Local`](https://docs.rs/chrono/latest/chrono/offset/struct.Local.html) timezone works with
  the current timezone of the OS.
* Types and operations are implemented to be reasonably efficient.

Chrono reads local timezone data from the operating system. Applications that need named timezones must provide a timezone database. Check the data revision before using [Chrono-TZ](https://crates.io/crates/chrono-tz) or [`tzfile`](https://crates.io/crates/tzfile).

## Documentation

Run `cargo doc --no-deps --open` to read the API reference for this checkout. The [upstream documentation](https://docs.rs/chrono/latest/chrono/) describes the crates.io release.

## Limitations

* Only the proleptic Gregorian calendar (i.e. extended to support older dates) is supported.
* Date types are limited to about +/- 262,000 years from the common epoch.
* Time types are limited to nanosecond accuracy.
* Leap seconds can be represented, but Chrono does not fully support them.
  See [Leap Second Handling](https://docs.rs/chrono/latest/chrono/naive/struct.NaiveTime.html#leap-second-handling).

## Crate features

Default features:

* `alloc`: Enable features that depend on allocation (primarily string formatting).
* `std`: Enables functionality that depends on the standard library. This is a superset of `alloc`
  and adds interoperation with standard library types and traits.
* `clock`: Enables reading the local timezone (`Local`). This is a superset of `now`.
* `now`: Enables reading the system time (`now`).
* `wasmbind`: Interface with the JS Date API for the `wasm32` target.

Optional features:

* `serde`: Enable serialization/deserialization via [serde].
* `rkyv`: Enable serialization/deserialization via [rkyv]. Without an explicit width selector,
  rkyv uses its 32-bit archived-pointer fallback.
* `rkyv-16`: Enable `rkyv` with 16-bit archived pointers.
* `rkyv-32`: Enable `rkyv` with an explicit 32-bit archived-pointer selector.
* `rkyv-64`: Enable `rkyv` with 64-bit archived pointers.
* `rkyv-validation`: Enable `rkyv` and checked archive validation through `bytecheck`.
* `arbitrary`: Construct arbitrary instances of a type with the Arbitrary crate.
* `unstable-locales`: Enable localization. This adds various methods with a `_localized` suffix.
  The implementation and API may change or even be removed in a patch release. Feedback welcome.
* `oldtime`: This feature no longer has any effect; it used to offer compatibility with the `time` 0.1 crate.

The `rkyv-16`, `rkyv-32`, and `rkyv-64` selectors are mutually exclusive with one another. Each
selector implies the base `rkyv` integration, as does `rkyv-validation`.

`rkyv` `0.8` archives are incompatible with `0.7` archives. The independent [`chrono-rkyv-migrate` workspace](https://github.com/strict-rs/strict-chrono/tree/upgrade/chrono-rkyv-migrate) provides an unpublished library and CLI that validate frozen `0.7` Chrono layouts and emit canonical little-endian `0.8` archives. Select the legacy pointer width and byte order at compile time. Application containers and custom timezone schemas can supply their own decoder through `LegacyDecode`.

See the [rkyv `0.8.0` release notes] for the upstream format boundary.

[serde]: https://github.com/serde-rs/serde
[rkyv]: https://github.com/rkyv/rkyv
[rkyv `0.8.0` release notes]: https://github.com/rkyv/rkyv/releases/tag/0.8.0

## Rust version requirements

This fork uses Rust 2024 and requires **Rust 1.100** or newer. The Windows bindings test also needs the nightly Rustfmt component to reproduce the checked-in layout.

## License

This project is licensed under either of

* [Apache License, Version 2.0](https://www.apache.org/licenses/LICENSE-2.0)
* [MIT License](https://opensource.org/licenses/MIT)

at your option.
