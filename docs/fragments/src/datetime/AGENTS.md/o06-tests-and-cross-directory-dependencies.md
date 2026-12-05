## Tests and cross-directory dependencies

Calendar arithmetic and parser tests share the crate's `DstTester` fixture. Its UTC+9/UTC+8 rules provide two distinct UTC instants at a fold and no matching instant at a gap. Check the actual offset when instant equality alone would miss it. Clock conversion tests cover both sides of the Unix epoch, the platform's precision, and the original sample on failure.

This directory consumes the other three: UTC storage and offset/arithmetic math bottom out in `../naive` (`NaiveDateTime::{MIN, MAX, checked_add_offset, overflowing_add_offset, …}`); timezone resolution comes from `../offset` (`TimeZone`, `Offset::fix`, `LocalResult`); formatting and parsing delegate to `../format` (`Parsed`, `parse*`, `write_rfc2822`/`write_rfc3339`, `DelayedFormat`, `StrftimeItems`). See those directories' `AGENTS.md` for their internals rather than duplicating them here.
