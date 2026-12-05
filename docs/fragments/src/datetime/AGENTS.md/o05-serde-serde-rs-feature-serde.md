## serde (`serde.rs`, feature `serde`)

The default `Serialize` writes an RFC 3339 string with `SecondsFormat::AutoSi` and `use_z = true`. The string visitor parses a `DateTime<FixedOffset>`, which the UTC and local deserializers then convert to their requested zone. The integer adapters at `crate::serde` support `ts_seconds`, `ts_milliseconds`, `ts_microseconds`, and `ts_nanoseconds` on `DateTime<Utc>`. Their `_option` variants support `Option<DateTime<Utc>>` via `#[serde(with = "...")]`. The nanosecond serializer returns an error when the timestamp exceeds the signed 64-bit range.
