## cfg gating and consumers

`alloc` gates `DelayedFormat`, the `Owned*` item variants, and the RFC writers. The RFC 3339 writer also builds with `serde`. `unstable-locales` gates `Locale`, `new_with_locale`, and the `format_localized*` paths. `ParseError` implements `Error` under `core-error` or `std`.

`datetime`, `naive/*`, and `offset` use the shared formatting and parsing APIs. The `FromStr` implementations for `Month`, `Weekday`, and `FixedOffset` use the private scanners here.
