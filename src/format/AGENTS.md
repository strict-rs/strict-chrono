<!-- Do not edit; generated file. -->

# src/format — the shared parse + format engine

Every `to_string`/`format`/`parse*` path in the crate routes through here — `DateTime`, the `Naive*` types, and the offset types own no parsing or formatting logic of their own. Keep this module's public `Item`/`Numeric`/`Fixed`/`ParseError` surface stable; it is the shared contract those types depend on.

## Pipeline and the shared `Item` vocabulary

One enum, `Item<'a>` (in `src/format.rs`), is the intermediate representation for both directions — which is exactly what lets a single format string round-trip:

`StrftimeItems` (`strftime.rs`) turns a format string into an iterator of `Item`s. `DelayedFormat` (`formatting.rs`) renders those items. `parse` (`parse.rs`) fills a `Parsed` from the same items, and its `resolve_*` methods assemble a `NaiveDate`, `NaiveTime`, `NaiveDateTime`, `DateTime`, or `FixedOffset`.

`Item` variants: `Literal` / `OwnedLiteral` (alloc) / `Space` / `OwnedSpace` (alloc) / `Numeric(Numeric, Pad)` / `Fixed(Fixed)` / `Error`. `Numeric` and `Fixed` are `#[non_exhaustive]` enums naming every field and format primitive (`Year`…`Timestamp`; `ShortMonthName`…`RFC3339`). Consumers build items through `StrftimeItems` or as `&[Item]` slices.

## File map

- `src/format.rs` defines the format items, numeric and fixed fields, padding, offset and second precision, and parse errors. It also implements `FromStr` for `Weekday` and `Month` with the calendar-name scanners.
- `strftime.rs` — `StrftimeItems`, the `%`-format-string lexer; `impl Iterator<Item = Item>`. `new` turns an invalid specifier into `Item::Error`; `new_lenient` turns it into a `Literal` of the raw text; `new_with_locale` (unstable-locales) recurses over locale format strings.
- `formatting.rs` owns the numeric and fixed-field renderers in `DelayedFormat<I>`, the offset precision rules, and the `write_rfc2822` and `write_rfc3339` functions. Both writers take a local calendar reading and its offset. `DelayedFormat` applies alignment to the complete rendered string. `NaiveTime` shares one clock-field writer across debug and RFC output.
- `parse.rs` owns `parse`, which requires complete consumption, and `parse_and_remainder`, which returns the unconsumed suffix. It implements the RFC 2822 grammar and both RFC 3339 grammars. The public `DateTime<FixedOffset>::parse_from_rfc3339` method calls the strict parser.
- `parsed.rs` — `Parsed`, the field accumulator and its consistency-checked resolution.
- `scan.rs` reads digits, fractional seconds, English calendar names, offsets, and RFC 2822 comments. Each scanner returns the unconsumed input. `OffsetSyntax` selects the offset grammar for each caller.
- `locales.rs` — `cfg`-selected name tables: `pure-rust-locales` under `unstable-locales`, hardcoded English (with `Locale` as a ZST) otherwise.

## `Parsed` resolution — the consistency contract

`Parsed` has 21 all-`Option` fields (year plus its div/mod-100 and ISO variants, quarter, month, week_from_sun/mon, isoweek, weekday, ordinal, day, hour_div_12/hour_mod_12, minute, second, nanosecond, timestamp, offset). Every `set_*` funnels through `set_if_consistent`: re-setting an already-set field to a **different** value returns `IMPOSSIBLE` (setting the same value is fine), and out-of-range values return `OUT_OF_RANGE`. That is how contradictory format inputs are rejected up front.

`resolve_naive_date`, `resolve_naive_time`, `resolve_naive_datetime_with_offset`, `resolve_fixed_offset`, `resolve_datetime`, and `resolve_datetime_with_timezone` build the requested value from the supplied fields. Each resolver checks that every other supplied field agrees with that value, including redundant fields such as the weekday or Unix timestamp. Two-digit years use a century heuristic (`+2000` if `< 70`, otherwise `+1900`). RFC 2822 uses `< 50`.

`Parsed::resolve_datetime_with_timezone` checks a supplied UTC timestamp against the zone's rules. `ZonedParseError::Offset` retains the UTC instant and the underlying lookup error. `ZonedParseError::Fields` retains the calendar parse error, including a conflict between a timestamp and a supplied offset.

## Invariants and gotchas to preserve

- **Leap seconds are represented uniformly** as second `60` / nanosecond `≥ 1_000_000_000`: `set_second` accepts 0–60, resolution folds `60` into `59` + an extra 1e9 nanos, formatting reconstructs `60` from `second + nanosecond / 1e9`, and timestamp reconciliation allows a ±1 s discrepancy. Do not "tidy" these bounds to 0–59 / 0–999_999_999.
- **Parsing ignores `Pad`** — the padding modifier only affects formatting. When parsing, `Numeric` items trim leading whitespace and consume up to the spec's intrinsic width, which is what lets packed forms like `%H%M%S` parse.
- `OffsetFormat::write_offset` rounds minute-precision offsets to the nearest minute and clamps their magnitude at 23 hours and 59 minutes. The regression test `test_offset_minute_rounding_no_24h_rollover` covers positive and negative offsets in the final minute.
- `InternalNumeric` and `InternalFixed` keep internal directive variants private. `%#z` selects `TimezoneOffsetPermissive` for parsing and returns `fmt::Error` when used for formatting. `test_parse_only_timezone_offset_permissive_no_panic` covers that contract. The fixed-width `Nanosecond{3,6,9}NoDot` variants write and parse fractional digits without a decimal point. `Numeric::Internal` has no values.
- **`Fixed::TimezoneName` (`%Z`) is offset-only** — chrono carries no zone abbreviations, so formatting prints the stored offset string and parsing skips the name without storing anything.

## cfg gating and consumers

`alloc` gates `DelayedFormat`, the `Owned*` item variants, and the RFC writers. The RFC 3339 writer also builds with `serde`. `unstable-locales` gates `Locale`, `new_with_locale`, and the `format_localized*` paths. `ParseError` implements `Error` under `core-error` or `std`.

`datetime`, `naive/*`, and `offset` use the shared formatting and parsing APIs. The `FromStr` implementations for `Month`, `Weekday`, and `FixedOffset` use the private scanners here.
