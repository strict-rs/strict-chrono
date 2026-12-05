## Pipeline and the shared `Item` vocabulary

One enum, `Item<'a>` (in `src/format.rs`), is the intermediate representation for both directions — which is exactly what lets a single format string round-trip:

`StrftimeItems` (`strftime.rs`) turns a format string into an iterator of `Item`s. `DelayedFormat` (`formatting.rs`) renders those items. `parse` (`parse.rs`) fills a `Parsed` from the same items, and its `resolve_*` methods assemble a `NaiveDate`, `NaiveTime`, `NaiveDateTime`, `DateTime`, or `FixedOffset`.

`Item` variants: `Literal` / `OwnedLiteral` (alloc) / `Space` / `OwnedSpace` (alloc) / `Numeric(Numeric, Pad)` / `Fixed(Fixed)` / `Error`. `Numeric` and `Fixed` are `#[non_exhaustive]` enums naming every field and format primitive (`Year`…`Timestamp`; `ShortMonthName`…`RFC3339`). Consumers build items through `StrftimeItems` or as `&[Item]` slices.
