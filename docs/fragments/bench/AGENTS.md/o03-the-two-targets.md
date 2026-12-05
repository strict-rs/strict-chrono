## The two targets

- `benches/chrono.rs` measures date construction, RFC 2822/3339 and `FromStr` parsing, RFC 2822/3339 formatting, `num_days_from_ce` against `num_days_from_ce_alt`, local clock acquisition, `StrftimeItems` lexing, `DelayedFormat` display and `write_to`, `NaiveDate::checked_add_signed`, and `with_hour`. The `unstable-locales` feature adds `bench_parse_strftime_localized` to the Criterion groups.
- `benches/serde.rs` — `NaiveDateTime` serialized through `serde_json`, string form vs `to_writer`.
