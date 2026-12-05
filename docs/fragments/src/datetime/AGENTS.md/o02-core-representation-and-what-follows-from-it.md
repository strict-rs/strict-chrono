## Core representation, and what follows from it

`DateTime<Tz>` holds exactly two fields: `datetime: NaiveDateTime` — **always in UTC** — and `offset: Tz::Offset`. No `Tz` value is stored, only its `Offset`, so the timezone object is reconstructed on demand via `TimeZone::from_offset`, and `Tz` never gates `Copy`/`Send`. The offset never changes the stored instant; it only derives the local wall-clock view, computed on demand as `datetime + offset.fix()`.

Two consequences drive most of the surprises here:

- **Equality, ordering, and hashing use the UTC instant only** — the offset is deliberately ignored. `PartialEq`/`PartialOrd` are cross-`Tz` (`DateTime<Tz>` vs `DateTime<Tz2>`) and compare `self.datetime` alone, so two values with different offsets but the same instant are `==` and hash-equal. Tests that also need to assert the offset compare it separately (a `norm()` helper).
- A fixed offset can place the local reading outside the public `NaiveDateTime` range at either UTC endpoint. Calendar field accessors, RFC writers, and the serde serializer can read the private buffer provided by `overflowing_naive_local()`. `naive_local()` and `date_naive()` return `None` at that boundary.
