## `Parsed` resolution — the consistency contract

`Parsed` has 21 all-`Option` fields (year plus its div/mod-100 and ISO variants, quarter, month, week_from_sun/mon, isoweek, weekday, ordinal, day, hour_div_12/hour_mod_12, minute, second, nanosecond, timestamp, offset). Every `set_*` funnels through `set_if_consistent`: re-setting an already-set field to a **different** value returns `IMPOSSIBLE` (setting the same value is fine), and out-of-range values return `OUT_OF_RANGE`. That is how contradictory format inputs are rejected up front.

`resolve_naive_date`, `resolve_naive_time`, `resolve_naive_datetime_with_offset`, `resolve_fixed_offset`, `resolve_datetime`, and `resolve_datetime_with_timezone` build the requested value from the supplied fields. Each resolver checks that every other supplied field agrees with that value, including redundant fields such as the weekday or Unix timestamp. Two-digit years use a century heuristic (`+2000` if `< 70`, otherwise `+1900`). RFC 2822 uses `< 50`.

`Parsed::resolve_datetime_with_timezone` checks a supplied UTC timestamp against the zone's rules. `ZonedParseError::Offset` retains the UTC instant and the underlying lookup error. `ZonedParseError::Fields` retains the calendar parse error, including a conflict between a timestamp and a supplied offset.
