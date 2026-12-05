## File map

- `src/format.rs` defines the format items, numeric and fixed fields, padding, offset and second precision, and parse errors. It also implements `FromStr` for `Weekday` and `Month` with the calendar-name scanners.
- `strftime.rs` — `StrftimeItems`, the `%`-format-string lexer; `impl Iterator<Item = Item>`. `new` turns an invalid specifier into `Item::Error`; `new_lenient` turns it into a `Literal` of the raw text; `new_with_locale` (unstable-locales) recurses over locale format strings.
- `formatting.rs` owns the numeric and fixed-field renderers in `DelayedFormat<I>`, the offset precision rules, and the `write_rfc2822` and `write_rfc3339` functions. Both writers take a local calendar reading and its offset. `DelayedFormat` applies alignment to the complete rendered string. `NaiveTime` shares one clock-field writer across debug and RFC output.
- `parse.rs` owns `parse`, which requires complete consumption, and `parse_and_remainder`, which returns the unconsumed suffix. It implements the RFC 2822 grammar and both RFC 3339 grammars. The public `DateTime<FixedOffset>::parse_from_rfc3339` method calls the strict parser.
- `parsed.rs` — `Parsed`, the field accumulator and its consistency-checked resolution.
- `scan.rs` reads digits, fractional seconds, English calendar names, offsets, and RFC 2822 comments. Each scanner returns the unconsumed input. `OffsetSyntax` selects the offset grammar for each caller.
- `locales.rs` — `cfg`-selected name tables: `pure-rust-locales` under `unstable-locales`, hardcoded English (with `Locale` as a ZST) otherwise.
