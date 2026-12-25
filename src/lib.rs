//! # Chrono: Date and Time for Rust
//!
//! <div class="warning">
//!
//! The upstream maintainers have deprecated Chrono and ended maintenance. They have also ended
//! timezone database updates for `chrono-tz` and recommend [jiff] or [time]. See [#1768] and
//! [RUSTSEC-2026-0543] for details.
//!
//! </div>
//!
//! [jiff]: https://crates.io/crates/jiff
//! [time]: https://crates.io/crates/time
//! [#1768]: https://github.com/chronotope/chrono/issues/1768
//! [RUSTSEC-2026-0543]: https://rustsec.org/advisories/RUSTSEC-2026-0543.html
//!
//! Chrono aims to provide all functionality needed to do correct operations on dates and times in
//! the [proleptic Gregorian calendar]:
//!
//! * The [`DateTime`] type is timezone-aware by default, with separate timezone-naive types.
//! * Operations that may produce an invalid or ambiguous date and time return `Option` or
//!   [`MappedLocalTime`].
//! * Configurable parsing and formatting with a `strftime` inspired date and time formatting
//!   syntax.
//! * The [`Local`] timezone works with the current timezone of the OS.
//! * Types and operations are implemented to be reasonably efficient.
//!
//! Chrono reads local timezone data from the operating system. Applications that need named
//! timezones must provide a timezone database. Check the data revision before using [Chrono-TZ] or
//! [`tzfile`].
//!
//! [proleptic Gregorian calendar]: https://en.wikipedia.org/wiki/Proleptic_Gregorian_calendar
//! [Chrono-TZ]: https://crates.io/crates/chrono-tz
//! [`tzfile`]: https://crates.io/crates/tzfile
//!
//! ### Features
//!
//! Chrono supports various runtime environments and operating systems, and has several features
//! that may be enabled or disabled.
//!
//! Default features:
//!
//! - `alloc`: Enable features that depend on allocation (primarily string formatting).
//! - `std`: Enables functionality that depends on the standard library. This is a superset of
//!   `alloc` and adds interoperation with standard library types and traits.
//! - `clock`: Enables reading the local timezone (`Local`). This is a superset of `now`.
//! - `now`: Enables reading the system time (`now`).
//! - `wasmbind`: Interface with the JS Date API for the `wasm32` target.
//!
//! Optional features:
//!
//! - `serde`: Enable serialization/deserialization via [serde].
//! - `rkyv`: Enable serialization/deserialization via [rkyv]. Without an explicit width selector,
//!   rkyv uses its 32-bit archived-pointer fallback.
//! - `rkyv-16`: Enable `rkyv` with 16-bit archived pointers.
//! - `rkyv-32`: Enable `rkyv` with an explicit 32-bit archived-pointer selector.
//! - `rkyv-64`: Enable `rkyv` with 64-bit archived pointers.
//! - `rkyv-validation`: Enable `rkyv` and checked archive validation through `bytecheck`.
//! - `arbitrary`: Construct arbitrary instances of a type with the Arbitrary crate.
//! - `unstable-locales`: Enable localization. This adds various methods with a `_localized` suffix.
//!   The implementation and API may change or even be removed in a patch release. Feedback welcome.
//! - `oldtime`: This feature no longer has any effect; it used to offer compatibility with the
//!   `time` 0.1 crate.
//!
//! The `rkyv-16`, `rkyv-32`, and `rkyv-64` selectors are mutually exclusive with one another. Each
//! selector implies the base `rkyv` integration, as does `rkyv-validation`.
//! Chrono's archived representations use the `rkyv` 0.8 format. Use a compatible reader with
//! the pointer width used to write the archive. The 0.7 archive format is incompatible with 0.8.
//!
//! See the [cargo docs] for examples of specifying features.
//!
//! [serde]: https://github.com/serde-rs/serde
//! [rkyv]: https://github.com/rkyv/rkyv
//! [cargo docs]: https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#choosing-features
//!
//! ## Overview
//!
//! ### Time delta / Duration
//!
//! Chrono has a [`TimeDelta`] type to represent the magnitude of a time span. This is an "accurate"
//! duration represented as seconds and nanoseconds, and does not represent "nominal" components
//! such as days or months.
//!
//! The [`TimeDelta`] type was previously named `Duration` (and is still available as a type alias
//! with that name). A notable difference with the similar [`core::time::Duration`] is that it is a
//! signed value instead of unsigned.
//!
//! Chrono currently only supports a small number of operations with [`core::time::Duration`].
//! You can convert between both types with the [`TimeDelta::from_std`] and [`TimeDelta::to_std`]
//! methods.
//!
//! ### Date and Time
//!
//! Chrono provides a [`DateTime`] type to represent a date and a time in a timezone.
//!
//! For more abstract moment-in-time tracking such as internal timekeeping that is unconcerned with
//! timezones, consider [`std::time::SystemTime`], which tracks your system clock, or
//! [`std::time::Instant`], which is an opaque but monotonically-increasing representation of a
//! moment in time.
//!
//! [`DateTime`] is timezone-aware and must be constructed from a [`TimeZone`] object, which defines
//! how the local date is converted to and back from the UTC date.
//! There are three well-known [`TimeZone`] implementations:
//!
//! * [`Utc`] specifies the UTC time zone. It is most efficient.
//!
//! * [`Local`] specifies the system local time zone.
//!
//! * [`FixedOffset`] specifies an arbitrary, fixed time zone such as UTC+09:00 or UTC-10:30. This
//!   often results from the parsed textual date and time. Since it stores the most information and
//!   does not depend on the system environment, you would want to normalize other `TimeZone`s into
//!   this type.
//!
//! [`DateTime`]s with different [`TimeZone`] types are distinct and do not mix, but can be
//! converted to each other using the [`DateTime::with_timezone`] method.
//!
//! Use `Utc::try_now` for a UTC reading and `Local::try_now` for the reading with its system
//! timezone offset.
//!
//! ```
//! # #[cfg(feature = "now")]
//! # fn main() -> Result<(), chrono::ClockError> {
//! use chrono::prelude::*;
//!
//! let utc: DateTime<Utc> = Utc::try_now()?;
//! println!("{utc}");
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "now"))]
//! # fn main() {}
//! ```
//!
//! ```
//! # #[cfg(feature = "clock")]
//! # fn main() -> Result<(), chrono::ClockError> {
//! use chrono::prelude::*;
//!
//! let local: DateTime<Local> = Local::try_now()?;
//! println!("{local}");
//! # Ok(())
//! # }
//! # #[cfg(not(feature = "clock"))]
//! # fn main() {}
//! ```
//!
//! Alternatively, you can create your own date and time. This is a bit verbose due to Rust's lack
//! of function and method overloading, but in turn we get a rich combination of initialization
//! methods.
//!
//! ```
//! use chrono::MappedLocalTime;
//! use chrono::prelude::*;
//! # fn main() -> impl std::process::Termination {
//! let readings = (|| {
//!   let day = NaiveDate::from_ymd_opt(2014, 7, 8)?;
//!   let wall = day.and_hms_opt(9, 10, 11)?;
//!   let direct = Utc.with_ymd_and_hms(2014, 7, 8, 9, 10, 11).single()?;
//!   let ordinal = NaiveDate::from_yo_opt(2014, 189)?;
//!   let week = NaiveDate::from_isoywd_opt(2014, 28, Weekday::Tue)?;
//!   let fractions = [
//!     day.and_hms_milli_opt(9, 10, 11, 12)?,
//!     day.and_hms_micro_opt(9, 10, 11, 12_000)?,
//!     day.and_hms_nano_opt(9, 10, 11, 12_000_000)?,
//!   ];
//!   let offset = FixedOffset::east_opt(32_400)?;
//!   let east = offset.resolve_local_datetime(day.and_hms_milli_opt(18, 10, 11, 12)?).single()?;
//!   #[cfg(feature = "clock")]
//!   let local_wall = Local.resolve_local_datetime(fractions[0]).single()?.naive_local()?;
//!   #[cfg(not(feature = "clock"))]
//!   let local_wall = fractions[0];
//!   Some((
//!     direct,
//!     wall,
//!     ordinal,
//!     week,
//!     fractions,
//!     east,
//!     local_wall,
//!     day.and_hms_opt(21, 15, 33)?,
//!   ))
//! })();
//! let evening = Utc.with_ymd_and_hms(2014, 7, 8, 21, 15, 33);
//! let invalid_hour = Utc.with_ymd_and_hms(2014, 7, 8, 80, 15, 33);
//! let invalid_day = Utc.with_ymd_and_hms(2014, 7, 38, 21, 15, 33);
//! strict_test_support::ensure_that(
//!   readings,
//!   "equivalent calendar dates, fractional units and timezone mappings",
//!   |sample| {
//!     sample.is_some_and(
//!       |(direct, wall, ordinal, week, fractions, east, local_wall, night)| {
//!         direct == wall.and_utc()
//!           && ordinal == wall.date()
//!           && week == ordinal
//!           && fractions
//!             .iter()
//!             .all(|fraction| *fraction == local_wall && fraction.and_utc() == east)
//!           && evening == MappedLocalTime::Single(night.and_utc())
//!           && invalid_hour == MappedLocalTime::None
//!           && invalid_day == MappedLocalTime::None
//!       },
//!     )
//!   },
//! )
//! .map(drop)
//! # }
//! ```
//!
//! Various properties are available to the date and time, and can be altered individually. Most of
//! them are defined in the traits [`Datelike`] and [`Timelike`] which you should `use` before.
//! Addition and subtraction is also supported.
//! The following illustrates most supported operations to the date and time:
//!
//! ```rust
//! use chrono::TimeDelta;
//! use chrono::prelude::*;
//! # fn main() -> impl std::process::Termination {
//! let calendar = NaiveDate::from_ymd_opt(2014, 11, 28);
//! let offset = FixedOffset::east_opt(32_400);
//! let local = calendar.and_then(|day| day.and_hms_nano_opt(21, 45, 59, 324_310_806));
//! let instant = local
//!   .zip(offset)
//!   .and_then(|(wall, zone)| zone.resolve_local_datetime(wall).single());
//! let utc = calendar
//!   .and_then(|day| day.and_hms_nano_opt(12, 45, 59, 324_310_806))
//!   .map(|wall| wall.and_utc());
//! let first = Utc.with_ymd_and_hms(2014, 11, 14, 8, 9, 10).single();
//! let second = Utc.with_ymd_and_hms(2014, 11, 14, 10, 9, 8).single();
//! let differences = first.zip(second).map(|(a, b)| {
//!   [
//!     a.signed_duration_since(b).num_seconds(),
//!     b.signed_duration_since(a).num_seconds(),
//!   ]
//! });
//! let span = TimeDelta::microseconds(1_000_000_000_000_000);
//! let shifted = [DateTime::UNIX_EPOCH + span, DateTime::UNIX_EPOCH - span];
//! let expected = [
//!   Utc.with_ymd_and_hms(2001, 9, 9, 1, 46, 40).single(),
//!   Utc.with_ymd_and_hms(1938, 4, 24, 22, 13, 20).single(),
//! ];
//! strict_test_support::ensure_that(
//!   (instant, differences, shifted),
//!   "calendar fields, checked setters and elapsed-time arithmetic",
//!   |&(sample, spans, changes)| {
//!     sample.is_some_and(|dt| {
//!       (dt.year(), dt.month(), dt.day(), dt.month0(), dt.day0()) == (2014, 11, 28, 10, 27)
//!         && (dt.hour(), dt.minute(), dt.second()) == (21, 45, 59)
//!         && dt.weekday() == Weekday::Fri
//!         && dt.weekday().number_from_monday() == 5
//!         && dt.ordinal() == 332
//!         && dt.num_days_from_ce() == Some(735_565)
//!         && dt.offset().fix().local_minus_utc() == 32_400
//!         && Some(dt.timezone()) == offset
//!         && Some(dt.to_utc()) == utc
//!         && dt.with_day(29).map(|day| day.weekday()) == Some(Weekday::Sat)
//!         && dt.with_day(32).is_none()
//!         && dt.with_year(-300).and_then(|day| day.num_days_from_ce()) == Some(-109_606)
//!     }) && spans == Some([-7_198, 7_198])
//!       && changes == expected
//!   },
//! )
//! .map(drop)
//! # }
//! ```
//!
//! ### Formatting and Parsing
//!
//! [`DateTime::format_with_pattern`] uses `strftime` directives.
//!
//! See [`format::strftime`](format::strftime#specifiers) documentation for full syntax and list of
//! specifiers.
//!
//! The default `to_string` method and `{:?}` specifier also give a reasonable representation.
//! Chrono also provides [`to_rfc2822`](DateTime::to_rfc2822) and
//! [`to_rfc3339`](DateTime::to_rfc3339) methods for well-known formats.
//!
//! Chrono now also provides date formatting in almost any language without the help of an
//! additional C library. This functionality is under the feature `unstable-locales`:
//!
//! ```toml
//! chrono = { version = "0.5", registry = "cargo-strict", features = ["unstable-locales"] }
//! ```
//!
//! The `unstable-locales` feature requires and implies at least the `alloc` feature.
//!
//! ```rust
//! # #[cfg(all(feature = "unstable-locales", feature = "alloc"))]
//! # fn main() -> impl std::process::Termination {
//! use chrono::prelude::*;
//! let outputs = Utc.with_ymd_and_hms(2014, 11, 28, 12, 0, 9).single().map(|reading| {
//!   let fields = ["%Y-%m-%d %H:%M:%S", "%a %b %e %T %Y", "%c"].map(|pattern| {
//!     let mut text = String::new();
//!     let written = reading.format_with_pattern(pattern).write_to(&mut text);
//!     (text, written)
//!   });
//!   let mut french = String::new();
//!   let localized =
//!     reading.format_localized("%A %e %B %Y, %T", Locale::fr_BE).write_to(&mut french);
//!   let fraction = reading.with_nanosecond(1).map(|instant| format!("{instant:?}"));
//!   (
//!     fields,
//!     (french, localized),
//!     reading.to_string(),
//!     reading.to_rfc2822(),
//!     reading.to_rfc3339(),
//!     format!("{reading:?}"),
//!     fraction,
//!   )
//! });
//! strict_test_support::ensure_that(
//!   outputs,
//!   "strftime, localized, RFC and fractional date displays",
//!   |result| {
//!     result.as_ref().is_some_and(
//!       |(fields, (french, localized), display, mail, rfc, debug, fraction)| {
//!         let expected =
//!           ["2014-11-28 12:00:09", "Fri Nov 28 12:00:09 2014", "Fri Nov 28 12:00:09 2014"];
//!         fields
//!           .iter()
//!           .zip(expected)
//!           .all(|((text, written), expected)| written.is_ok() && text == expected)
//!           && localized.is_ok()
//!           && french == "vendredi 28 novembre 2014, 12:00:09"
//!           && display == "2014-11-28 12:00:09 UTC"
//!           && mail.as_deref() == Ok("Fri, 28 Nov 2014 12:00:09 +0000")
//!           && rfc == "2014-11-28T12:00:09+00:00"
//!           && debug == "2014-11-28T12:00:09Z"
//!           && fraction.as_deref() == Some("2014-11-28T12:00:09.000000001Z")
//!       },
//!     )
//!   },
//! )
//! .map(drop)
//! # }
//! # #[cfg(not(all(feature = "unstable-locales", feature = "alloc")))]
//! # fn main() {}
//! ```
//!
//! Parsing can be done with two methods:
//!
//! 1. The standard [`FromStr`](std::str::FromStr) trait (and [`parse`](str::parse) method on a
//!    string) can be used for parsing `DateTime<FixedOffset>`, `DateTime<Utc>` and
//!    `DateTime<Local>` values. This parses what the `{:?}` ([`std::fmt::Debug`] format specifier
//!    prints, and requires the offset to be present.
//!
//! 2. [`DateTime::parse_from_str`] parses a date and time with offsets and returns
//!    `DateTime<FixedOffset>`. This should be used when the offset is a part of input and the
//!    caller cannot guess that. It *cannot* be used when the offset can be missing.
//!    [`DateTime::parse_from_rfc2822`] and [`DateTime::parse_from_rfc3339`] are similar but for
//!    well-known formats.
//!
//! More detailed control over the parsing process is available via [`format`](mod@format) module.
//!
//! ```rust
//! use chrono::prelude::*;
//! # fn main() -> impl std::process::Termination {
//! let reference = Utc.with_ymd_and_hms(2014, 11, 28, 12, 0, 9).single();
//! let utc = ["2014-11-28T12:00:09Z", "2014-11-28T21:00:09+09:00"].map(str::parse::<DateTime<Utc>>);
//! let fixed = [
//!   "2014-11-28T21:00:09+09:00".parse::<DateTime<FixedOffset>>(),
//!   DateTime::parse_from_str("2014-11-28 21:00:09 +09:00", "%Y-%m-%d %H:%M:%S %z"),
//!   DateTime::parse_from_rfc2822("Fri, 28 Nov 2014 21:00:09 +0900"),
//!   DateTime::parse_from_rfc3339("2014-11-28T21:00:09+09:00"),
//! ];
//! let invalid = [
//!   DateTime::parse_from_str("Fri Nov 28 12:00:09", "%a %b %e %T %Y"),
//!   DateTime::parse_from_str("Fri Nov 28 12:00:09", "%a %b %e %T"),
//!   DateTime::parse_from_str("Sat Nov 28 12:00:09 2014", "%a %b %e %T %Y"),
//! ];
//! strict_test_support::ensure_that(
//!   (utc, fixed, invalid),
//!   "complete consistent fields resolve to the same instant",
//!   |(utc, fixed, invalid)| {
//!     reference.as_ref().is_some_and(|expected| {
//!       utc.iter().all(|result| result.as_ref() == Ok(expected))
//!         && fixed.iter().all(|result| {
//!           result.as_ref().is_ok_and(|instant| {
//!             instant == expected && instant.offset().local_minus_utc() == 32_400
//!           })
//!         })
//!     }) && invalid.iter().all(Result::is_err)
//!   },
//! )
//! .map(drop)
//! # }
//! ```
//!
//! Again: See [`format::strftime`](format::strftime#specifiers) documentation for full syntax and
//! list of specifiers.
//!
//! ### Conversion from and to EPOCH timestamps
//!
//! Use [`DateTime::from_timestamp(seconds, nanoseconds)`](DateTime::from_timestamp)
//! to construct a [`DateTime<Utc>`] from a UNIX timestamp
//! (seconds, nanoseconds that passed since January 1st 1970).
//!
//! Use [`DateTime.timestamp`](DateTime::timestamp) to get the timestamp (in seconds)
//! from a [`DateTime`]. Additionally, you can use
//! [`DateTime.timestamp_subsec_nanos`](DateTime::timestamp_subsec_nanos)
//! to get the number of additional number of nanoseconds.
//!
//! ```
//! # #[cfg(feature = "alloc")]
//! # fn main() -> impl std::process::Termination {
//! use chrono::DateTime;
//!
//! let text = "Fri, 14 Jul 2017 02:40:00 +0000";
//! let timestamp = 1_500_000_000;
//!
//! // Construct a datetime from an epoch timestamp, then render it.
//! let rendered = DateTime::from_timestamp_secs(timestamp).map(|instant| instant.to_rfc2822());
//! // Read the epoch timestamp from a parsed datetime.
//! let parsed = DateTime::parse_from_rfc2822(text).map(|instant| instant.timestamp());
//! strict_test_support::ensure_eq(
//!   (rendered, parsed),
//!   (Some(Ok(text.to_owned())), Ok(timestamp)),
//!   "the text and epoch timestamp identify the same instant",
//! )
//! .map(drop)
//! # }
//! # #[cfg(not(feature = "alloc"))]
//! # fn main() {}
//! ```
//!
//! ### Naive date and time
//!
//! Use [`NaiveDate`] for a calendar date, [`NaiveTime`] for a clock reading, and
//! [`NaiveDateTime`] for a date and time without a timezone.
//!
//! They have almost equivalent interfaces as their timezone-aware twins, but are not associated to
//! time zones obviously and can be quite low-level. They are mostly useful for building blocks for
//! higher-level types.
//!
//! [`DateTime::naive_local`] returns the local calendar and clock reading if it fits.
//! [`DateTime::naive_utc`] returns the UTC reading, and [`DateTime::date_naive`] returns the local
//! date. When a time is supplied, combine it with the date using [`NaiveDate::and_time`].
//! [`TimeZone::resolve_local_datetime`] accepts that reading and retains any ambiguous mapping.
//!
//! ## Limitations
//!
//! * Only the proleptic Gregorian calendar (i.e. extended to support older dates) is supported.
//! * Date types are limited to about +/- 262,000 years from the common epoch.
//! * Time types are limited to nanosecond accuracy.
//! * Leap seconds can be represented, but Chrono does not fully support them. See [Leap Second
//!   Handling](NaiveTime#leap-second-handling).
//!
//! ## Rust version requirements
//!
//! This fork uses Rust 2024 and requires **Rust 1.100** or newer.
//!
//! ## Relation between chrono and time 0.1
//!
//! Rust first had a `time` module added to `std` in its 0.7 release. It later moved to
//! `libextra`, and then to a `libtime` library shipped alongside the standard library. In 2014
//! work on chrono started in order to provide a full-featured date and time library in Rust.
//! Some improvements from chrono made it into the standard library; notably, `chrono::Duration`
//! was included as `std::time::Duration` ([rust#15934]) in 2014.
//!
//! In preparation of Rust 1.0 at the end of 2014 `libtime` was moved out of the Rust distro and
//! into the `time` crate to eventually be redesigned ([rust#18832], [rust#18858]), like the
//! `num` and `rand` crates. Of course chrono kept its dependency on this `time` crate. `time`
//! started re-exporting `std::time::Duration` during this period. Later, the standard library was
//! changed to have a more limited unsigned `Duration` type ([rust#24920], [RFC 1040]), while the
//! `time` crate kept the full functionality with `time::Duration`. `time::Duration` had been a
//! part of chrono's public API.
//!
//! By 2016 `time` 0.1 lived under the `rust-lang-deprecated` organisation and was not actively
//! maintained ([time#136]). chrono absorbed the platform functionality and `Duration` type of the
//! `time` crate in [chrono#478] (the work started in [chrono#286]). In order to preserve
//! compatibility with downstream crates depending on `time` and `chrono` sharing a `Duration`
//! type, chrono kept depending on time 0.1. chrono offered the option to opt out of the `time`
//! dependency by disabling the `oldtime` feature (swapping it out for an effectively similar
//! chrono type). In 2019, @jhpratt took over maintenance on the `time` crate and released what
//! amounts to a new crate as `time` 0.2.
//!
//! [rust#15934]: https://github.com/rust-lang/rust/pull/15934
//! [rust#18832]: https://github.com/rust-lang/rust/pull/18832#issuecomment-62448221
//! [rust#18858]: https://github.com/rust-lang/rust/pull/18858
//! [rust#24920]: https://github.com/rust-lang/rust/pull/24920
//! [RFC 1040]: https://rust-lang.github.io/rfcs/1040-duration-reform.html
//! [time#136]: https://github.com/time-rs/time/issues/136
//! [chrono#286]: https://github.com/chronotope/chrono/pull/286
//! [chrono#478]: https://github.com/chronotope/chrono/pull/478
//!
//! ## Security advisories
//!
//! In November of 2020 [CVE-2020-26235] and [RUSTSEC-2020-0071] were opened against the `time`
//! crate. @quininer had found that calls to `localtime_r` may be unsound ([chrono#499]).
//! Eventually, almost a year later, this was also made into a security advisory against chrono as
//! [RUSTSEC-2020-0159], which had platform code similar to `time`.
//!
//! On Unix-like systems a process is given a timezone id or description via the `TZ` environment
//! variable. We need this timezone data to calculate the current local time from a value that is
//! in UTC, such as the time from the system clock. `time` 0.1 and chrono used the POSIX function
//! `localtime_r` to do the conversion to local time, which reads the `TZ` variable.
//!
//! Rust assumes the environment to be writable and uses locks to access it from multiple threads.
//! Some other programming languages and libraries use similar locking strategies, but these are
//! typically not shared across languages. More importantly, POSIX declares modifying the
//! environment in a multi-threaded process as unsafe, and `getenv` in libc can't be changed to
//! take a lock because it returns a pointer to the data (see [rust#27970] for more discussion).
//!
//! Since version 4.20 chrono no longer uses `localtime_r`, instead using Rust code to query the
//! timezone (from the `TZ` variable or via `iana-time-zone` as a fallback) and work with data
//! from the system timezone database directly. The code for this was forked from the [tz-rs crate]
//! by @x-hgg-x. As such, chrono now respects the Rust lock when reading the `TZ` environment
//! variable. In general, code should avoid modifying the environment.
//!
//! [CVE-2020-26235]: https://nvd.nist.gov/vuln/detail/CVE-2020-26235
//! [RUSTSEC-2020-0071]: https://rustsec.org/advisories/RUSTSEC-2020-0071
//! [chrono#499]: https://github.com/chronotope/chrono/pull/499
//! [RUSTSEC-2020-0159]: https://rustsec.org/advisories/RUSTSEC-2020-0159.html
//! [rust#27970]: https://github.com/rust-lang/rust/issues/27970
//! [chrono#677]: https://github.com/chronotope/chrono/pull/677
//! [tz-rs crate]: https://crates.io/crates/tz-rs
//!
//! ## Removing time 0.1
//!
//! Because time 0.1 has been unmaintained for years, however, the security advisory mentioned
//! above has not been addressed. While chrono maintainers were careful not to break backwards
//! compatibility with the `time::Duration` type, there has been a long stream of issues from
//! users inquiring about the time 0.1 dependency with the vulnerability. We investigated the
//! potential breakage of removing the time 0.1 dependency in [chrono#1095] using a crater-like
//! experiment and determined that the potential for breaking (public) dependencies is very low.
//! We reached out to those few crates that did still depend on compatibility with time 0.1.
//!
//! As such, for chrono 0.4.30 we have decided to swap out the time 0.1 `Duration` implementation
//! for a local one that will offer a strict superset of the existing API going forward. This
//! will prevent most downstream users from being affected by the security vulnerability in time
//! 0.1 while minimizing the ecosystem impact of semver-incompatible version churn.
//!
//! [chrono#1095]: https://github.com/chronotope/chrono/pull/1095

#![doc(html_root_url = "https://docs.rs/chrono/latest/", test(attr(deny(warnings))))]
#![warn(unreachable_pub)]
#![warn(clippy::tests_outside_test_module)]
#![cfg_attr(not(any(feature = "std", test)), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(all(feature = "alloc", not(feature = "std"), not(test)))]
extern crate alloc;

#[cfg(test)]
#[cfg(feature = "rkyv")]
mod rkyv_contract_test;
#[cfg(all(test, feature = "rkyv-validation"))]
mod rkyv_test;
mod time_delta;
#[doc(no_inline)]
#[cfg(any(feature = "std", feature = "core-error"))]
pub use time_delta::OutOfRangeError;
pub use time_delta::TimeDelta;

/// Alias of [`TimeDelta`].
pub type Duration = TimeDelta;

#[cfg(any(feature = "std", feature = "core-error"))]
use core::error::Error;
use core::fmt;

/// Format each enum variant with a static tag and its native fields through `defmt::write!`.
///
/// Each arm pairs a Rust variant with the literal registered in the firmware's format table.
/// The decoder uses that table to recover the variant name and the field types. Sending a
/// dynamically formatted name would send the text with every reading instead of a static tag.
#[cfg(feature = "defmt")]
macro_rules! defmt_enum {
  ($target:ty $(where $parameter:ident)?; $($pattern:pat => $tag:literal $(, $field:expr)*;)+) => {
    impl $(<$parameter: defmt::Format>)? defmt::Format for $target {
      fn format(&self, formatter: defmt::Formatter<'_>) {
        match *self {
          $($pattern => defmt::write!(formatter, $tag $(, $field)*),)+
        }
      }
    }
  };
}

#[cfg(feature = "defmt")]
pub(crate) use defmt_enum;

/// Write a static defmt format with fields from the formatted value.
#[cfg(feature = "defmt")]
macro_rules! defmt_fields {
  ($target:ty, $tag:literal $(, $field:tt)* $(,)?) => {
    impl defmt::Format for $target {
      fn format(&self, formatter: defmt::Formatter<'_>) {
        defmt::write!(formatter, $tag $(, self.$field)*);
      }
    }
  };
}

#[cfg(feature = "defmt")]
pub(crate) use defmt_fields;

/// Give ordered calendar values the same native and archived comparison capabilities.
macro_rules! ordered_archive {
  ($value:item) => {
    #[cfg_attr(
      feature = "rkyv",
      derive(::rkyv::Archive, ::rkyv::Deserialize, ::rkyv::Serialize),
      rkyv(
        compare(PartialEq, PartialOrd),
        derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)
      )
    )]
    $value
  };
}

pub(crate) use ordered_archive;

/// A convenience module appropriate for glob imports (`use chrono::prelude::*;`).
pub mod prelude {
  pub use crate::DateTime;
  pub use crate::Datelike;
  pub use crate::FixedOffset;
  #[cfg(feature = "clock")]
  pub use crate::Local;
  #[cfg(all(feature = "unstable-locales", feature = "alloc"))]
  pub use crate::Locale;
  pub use crate::Month;
  pub use crate::NaiveDate;
  pub use crate::NaiveDateTime;
  pub use crate::NaiveTime;
  pub use crate::Offset;
  pub use crate::SecondsFormat;
  pub use crate::SubsecRound;
  pub use crate::TimeZone;
  pub use crate::Timelike;
  pub use crate::Utc;
  pub use crate::Weekday;
}

mod datetime;
#[cfg(feature = "now")]
pub use datetime::ClockError;
pub use datetime::DateTime;
#[cfg(any(
  feature = "std",
  all(
    target_family = "wasm",
    feature = "wasmbind",
    not(any(target_os = "emscripten", target_os = "wasi", target_os = "linux"))
  )
))]
pub use datetime::DateTimeConversionError;
/// Earliest supported UTC date and time.
#[deprecated(since = "0.4.20", note = "Use DateTime::MIN_UTC instead")]
pub const MIN_DATETIME: DateTime<Utc> = DateTime::<Utc>::MIN_UTC;
/// Latest supported UTC date and time.
#[deprecated(since = "0.4.20", note = "Use DateTime::MAX_UTC instead")]
pub const MAX_DATETIME: DateTime<Utc> = DateTime::<Utc>::MAX_UTC;
#[cfg(feature = "std")]
pub use datetime::SystemTimeRangeError;

pub mod format;
/// L10n locales.
#[cfg(feature = "unstable-locales")]
pub use format::Locale;
pub use format::ParseError;
pub use format::ParseResult;
pub use format::SecondsFormat;
pub use format::ZonedParseError;

pub mod naive;
#[doc(inline)]
pub use naive::Days;
pub use naive::IsoWeek;
#[doc(inline)]
pub use naive::NaiveDate;
#[doc(inline)]
pub use naive::NaiveDateTime;
#[doc(inline)]
pub use naive::NaiveTime;
pub use naive::NaiveWeek;

pub mod offset;
#[doc(inline)]
pub use offset::FixedOffset;
#[cfg(feature = "clock")]
#[doc(inline)]
pub use offset::Local;
#[cfg(feature = "clock")]
pub use offset::LocalOffsetError;
#[doc(hidden)]
pub use offset::LocalResult;
pub use offset::MappedLocalTime;
#[doc(inline)]
pub use offset::Offset;
#[doc(inline)]
pub use offset::TimeZone;
#[doc(inline)]
pub use offset::Utc;

pub mod round;
pub use round::DurationRound;
pub use round::RoundingError;
pub use round::SubsecRound;

/// Weekday names, numbering conventions, and cyclic arithmetic.
mod weekday;
#[doc(no_inline)]
pub use weekday::ParseWeekdayError;
pub use weekday::Weekday;

/// Sets of weekdays encoded in the low seven bits of a byte.
mod weekday_set;
pub use weekday_set::WeekdaySet;

/// Calendar month names, numbering, and month intervals.
mod month;
pub use month::Month;
pub use month::Months;
#[doc(no_inline)]
pub use month::ParseMonthError;

/// Field access and updates shared by date and time types.
mod traits;
/// Serialization/Deserialization with serde
///
/// The [`DateTime`] type has default implementations for (de)serializing to/from the [RFC 3339]
/// format. This module provides alternatives for serializing to timestamps.
///
/// The alternatives are for use with serde's [`with` annotation] combined with the module name.
/// Alternatively the individual `serialize` and `deserialize` functions in each module can be used
/// with serde's [`serialize_with`] and [`deserialize_with`] annotations.
///
/// *Available on crate feature 'serde' only.*
///
/// [RFC 3339]: https://tools.ietf.org/html/rfc3339
/// [`with` annotation]: https://serde.rs/field-attrs.html#with
/// [`serialize_with`]: https://serde.rs/field-attrs.html#serialize_with
/// [`deserialize_with`]: https://serde.rs/field-attrs.html#deserialize_with
#[cfg(feature = "serde")]
pub use datetime::serde;
#[cfg(feature = "__internal_bench")]
#[doc(hidden)]
pub use naive::__BenchYearFlags;
pub use traits::Datelike;
pub use traits::Timelike;

/// Zero-copy serialization/deserialization with rkyv.
///
/// This module re-exports the `Archived*` versions of chrono's types.
#[cfg(feature = "rkyv")]
pub mod rkyv {
  pub use crate::datetime::ArchivedDateTime;
  pub use crate::month::ArchivedMonth;
  pub use crate::naive::date::ArchivedNaiveDate;
  pub use crate::naive::datetime::ArchivedNaiveDateTime;
  pub use crate::naive::isoweek::ArchivedIsoWeek;
  pub use crate::naive::time::ArchivedNaiveTime;
  pub use crate::offset::fixed::ArchivedFixedOffset;
  #[cfg(feature = "clock")]
  pub use crate::offset::local::ArchivedLocal;
  pub use crate::offset::utc::ArchivedUtc;
  pub use crate::time_delta::ArchivedTimeDelta;
  pub use crate::weekday::ArchivedWeekday;

  /// Alias of [`ArchivedTimeDelta`]
  pub type ArchivedDuration = ArchivedTimeDelta;

  #[cfg(all(test, feature = "rkyv-validation"))]
  pub(crate) use archive_test_support::ArchiveCheck;
  #[cfg(all(test, feature = "rkyv-validation"))]
  pub(crate) use archive_test_support::ArchiveFailure;
  #[cfg(all(test, feature = "rkyv-validation"))]
  pub(crate) use archive_test_support::check_archives;
  #[cfg(all(test, feature = "rkyv-validation"))]
  pub(crate) use archive_test_support::inspect_archive;

  /// Typed round-trip checks for archived calendar types, available only in test builds.
  #[cfg(all(test, feature = "rkyv-validation"))]
  pub mod archive_test_support {
    use ::rkyv::Archive;
    use ::rkyv::Deserialize;
    use ::rkyv::Serialize;
    use ::rkyv::api::low::LowSerializer;
    use ::rkyv::api::low::LowValidator;
    use ::rkyv::api::low::from_bytes;
    use ::rkyv::api::low::to_bytes_in_with_alloc;
    use ::rkyv::bytecheck::CheckBytes;
    use ::rkyv::de::pooling::Unpool;
    use ::rkyv::rancor::Failure;
    use ::rkyv::rancor::Strategy;
    use ::rkyv::ser::allocator::SubAllocator;
    use ::rkyv::ser::writer::Buffer;
    use ::rkyv::util::Align;

    /// Every input and its checked decoding result, in input order.
    type ArchiveReadings<Reading, const COUNT: usize> = [(Reading, Result<Reading, Failure>); COUNT];

    /// Checked round trips retain the full batch on either outcome.
    pub(crate) type ArchiveFailure<Reading, const COUNT: usize> =
      Box<strict_test_support::PredicateFailure<ArchiveReadings<Reading, COUNT>>>;

    /// The original and decoded samples are available after success or a mismatch.
    pub(crate) type ArchiveCheck<Reading, const COUNT: usize> = Result<ArchiveReadings<Reading, COUNT>, ArchiveFailure<Reading, COUNT>>;

    /// Archive and validate each sample without enabling `rkyv/alloc`.
    pub(crate) fn check_archives<Reading, const COUNT: usize>(
      originals: [Reading; COUNT],
      equivalent: impl Fn(&Reading, &Reading) -> bool,
    ) -> ArchiveCheck<Reading, COUNT>
    where
      Reading: Archive + for<'output, 'scratch> Serialize<LowSerializer<Buffer<'output>, SubAllocator<'scratch>, Failure>>,
      Reading::Archived: for<'bytes> CheckBytes<LowValidator<'bytes, Failure>> + Deserialize<Reading, Strategy<Unpool, Failure>>,
    {
      use core::convert::identity;
      let readings = originals.map(|original| {
        let decoded = inspect_archive(&original, from_bytes::<Reading, Failure>).and_then(identity);
        (original, decoded)
      });
      strict_test_support::ensure_that(readings, "checked archive preserves each original reading", |batch| {
        batch
          .iter()
          .all(|round_trip| round_trip.1.as_ref().is_ok_and(|reading| equivalent(&round_trip.0, reading)))
      })
      .map_err(Box::new)
    }

    /// Archives one value and lets a test inspect its initialized byte slice.
    pub(crate) fn inspect_archive<Reading, Observation>(
      original: &Reading,
      inspect: impl FnOnce(&[u8]) -> Observation,
    ) -> Result<Observation, Failure>
    where
      for<'output, 'scratch> Reading: Serialize<LowSerializer<Buffer<'output>, SubAllocator<'scratch>, Failure>>,
    {
      use core::mem::MaybeUninit;
      /// Capacity of the archive writer and scratch allocator.
      const ARCHIVE_CAPACITY: usize = 256;
      let mut output = Align([MaybeUninit::<u8>::uninit(); ARCHIVE_CAPACITY]);
      let mut scratch = [MaybeUninit::<u8>::uninit(); ARCHIVE_CAPACITY];
      let bytes = to_bytes_in_with_alloc::<_, _, Failure>(original, Buffer::from(&mut *output), SubAllocator::new(&mut scratch))?;
      Ok(inspect(&bytes))
    }
  }
}

/// Out of range error type used in various converting APIs
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub struct OutOfRange {
  /// Keeps construction of the range error inside the calendar conversions.
  _private: (),
}

impl OutOfRange {
  /// Construct a range error for an unrepresentable conversion.
  const fn new() -> Self {
    Self {
      _private: ()
    }
  }
}

impl fmt::Display for OutOfRange {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "out of range")
  }
}

impl fmt::Debug for OutOfRange {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "out of range")
  }
}

#[cfg(feature = "defmt")]
impl defmt::Format for OutOfRange {
  fn format(&self, fmt: defmt::Formatter<'_>) {
    defmt::write!(fmt, "out of range");
  }
}

#[cfg(any(feature = "std", feature = "core-error"))]
impl Error for OutOfRange {}

/// Look up a calendar or locale table entry using the same bounded key on every pointer width.
const fn calendar_entry<Entry>(table: &[Entry], key: u32) -> Option<&Entry> {
  let [low, high, 0, 0] = key.to_le_bytes() else { return None };
  let mut address = 0_usize.to_le_bytes();
  address[0] = low;
  address[1] = high;
  let (_, suffix) = crate::try_opt!(table.split_at_checked(usize::from_le_bytes(address)));
  suffix.first()
}

/// Lossless signed widening for the const calendar and duration APIs.
const fn wide_i32(component: i32) -> i64 {
  let [least, second, third, most] = component.to_le_bytes();
  let sign = if component.is_negative() { u8::MAX } else { 0 };
  i64::from_le_bytes([least, second, third, most, sign, sign, sign, sign])
}

/// Checked signed narrowing for const constructors. A round trip verifies the sign extension.
const fn narrow_i32(count: i64) -> Option<i32> {
  let [least, second, third, most, ..] = count.to_le_bytes();
  let narrowed = i32::from_le_bytes([least, second, third, most]);
  if wide_i32(narrowed) == count {
    Some(narrowed)
  } else {
    None
  }
}

/// Propagate absence from a const constructor.
#[macro_export]
#[doc(hidden)]
macro_rules! try_opt {
  ($expression:expr) => {
    match $expression {
      Some(present) => present,
      None => return None,
    }
  };
}

/// A failed calendar assertion retains its complete sample, even for a table of readings.
#[cfg(test)]
type PredicateTest<Sample, Output = ()> = Result<Output, Box<strict_test_support::PredicateFailure<Sample>>>;

/// A successful fixture check returns the sample for further observations.
#[cfg(test)]
type CheckedSample<Sample> = PredicateTest<Sample, Sample>;

/// A failed comparison retains both observed and expected values outside the test's return stack.
#[cfg(test)]
type ComparisonTest<Observed, Expected = Observed> = Result<(), Box<strict_test_support::ComparisonFailure<Observed, Expected>>>;

#[cfg(test)]
use core::convert::Infallible;
#[cfg(test)]
use core::marker::PhantomData;
#[cfg(test)]
use core::str::FromStr;
#[cfg(test)]
use std::rc::Rc;

#[cfg(all(test, feature = "serde"))]
use ::serde::de::DeserializeOwned;
#[cfg(all(test, feature = "serde"))]
use bincode::config::standard;
#[cfg(all(test, feature = "serde"))]
use bincode::error::DecodeError;
#[cfg(all(test, feature = "serde"))]
use bincode::error::EncodeError;
#[cfg(all(test, feature = "serde"))]
use bincode::serde::decode_from_slice;
#[cfg(all(test, feature = "serde"))]
use bincode::serde::encode_to_vec;

/// A decoded reading and the number of encoded bytes it consumed.
#[cfg(all(test, feature = "serde"))]
type DecodedBinary<Reading> = Result<(Reading, usize), DecodeError>;

/// A binary sample, its encoded bytes and its native encoding and decoding results.
#[cfg(all(test, feature = "serde"))]
type BinaryReading<Reading> = Option<(Reading, Result<(Vec<u8>, DecodedBinary<Reading>), EncodeError>)>;

/// Exercise a serde implementation with a non-self-describing binary format.
#[cfg(all(test, feature = "serde"))]
fn check_binary<Reading: ::serde::Serialize + DeserializeOwned>(
  sample: Option<Reading>,
  equivalent: impl FnOnce(&Reading, &Reading) -> bool,
) -> CheckedSample<BinaryReading<Reading>> {
  let round_trip = sample.map(|original| {
    let encoded = encode_to_vec(&original, standard()).map(|bytes| {
      let decoded = decode_from_slice(&bytes, standard());
      (bytes, decoded)
    });
    (original, encoded)
  });
  strict_test_support::ensure_that(
    round_trip,
    "binary decoding consumes every encoded byte and preserves the calendar reading",
    |observation: &BinaryReading<Reading>| {
      observation.as_ref().is_some_and(|reading| {
        reading.1.as_ref().is_ok_and(|archive| {
          archive
            .1
            .as_ref()
            .is_ok_and(|decoded| decoded.1 == archive.0.len() && equivalent(&reading.0, &decoded.0))
        })
      })
    },
  )
  .map_err(Box::new)
}

/// The input, expected acceptance, original parser result and reparsed debug spelling.
#[cfg(test)]
type ParsedText<Reading> = (&'static str, bool, ParseResult<Reading>, Option<(String, ParseResult<Reading>)>);
/// Complete text round-trip evidence for the first failed input.
#[cfg(test)]
type TextFailure<Reading> = Box<strict_test_support::PredicateFailure<ParsedText<Reading>>>;

/// Check each type's accepted and rejected spellings through its public parser and Debug output.
#[cfg(test)]
fn text_round_trips<Reading: FromStr<Err = ParseError> + fmt::Debug + PartialEq>(
  valid: &[&'static str],
  invalid: &[&'static str],
) -> Result<Vec<ParsedText<Reading>>, TextFailure<Reading>> {
  valid
    .iter()
    .map(|&input| (input, true))
    .chain(invalid.iter().map(|&input| (input, false)))
    .map(|(input, accepted)| {
      let decoded = input.parse::<Reading>();
      let reparsed = decoded.as_ref().ok().map(|reading| {
        let spelling = format!("{reading:?}");
        let round_trip = spelling.parse::<Reading>();
        (spelling, round_trip)
      });
      strict_test_support::ensure_that(
        (input, accepted, decoded, reparsed),
        "accepted text survives Debug round trip and invalid text is rejected",
        |&(_, accepted_input, ref reading, ref round_trip)| {
          if accepted_input {
            reading
              .as_ref()
              .is_ok_and(|original| round_trip.as_ref().is_some_and(|entry| entry.1.as_ref() == Ok(original)))
          } else {
            reading.is_err() && round_trip.is_none()
          }
        },
      )
      .map_err(Box::new)
    })
    .collect()
}
/// A thread-local rule source whose known offset covers only the Unix epoch.
#[derive(Clone, Debug, Default)]
#[cfg(test)]
struct EpochRules(PhantomData<Rc<()>>);

/// The UTC instant outside this fixture's rule coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("no timezone rule for {0}")]
#[cfg(test)]
struct RulesUnavailable(NaiveDateTime);

#[cfg(test)]
impl TimeZone for EpochRules {
  type Offset = FixedOffset;
  type OffsetError = RulesUnavailable;

  fn from_offset(_: &FixedOffset) -> Self {
    Self::default()
  }

  fn offset_from_local_datetime(&self, wall: NaiveDateTime) -> MappedLocalTime<FixedOffset> {
    self
      .offset_from_utc_datetime(wall)
      .map_or(MappedLocalTime::None, MappedLocalTime::Single)
  }

  fn offset_from_utc_datetime(&self, utc: NaiveDateTime) -> Result<FixedOffset, Self::OffsetError> {
    if utc == DateTime::UNIX_EPOCH.naive_utc() {
      Ok(Utc.fix())
    } else {
      Err(RulesUnavailable(utc))
    }
  }
}

/// Construct a zoned fixture directly from calendar fields, retaining gaps, folds, and invalid
/// fields. Fractional seconds use Chrono's nanosecond representation.
#[cfg(test)]
fn zoned_reading<Zone: TimeZone>(
  zone: &Zone,
  (year, month, day): (i32, u32, u32),
  (hour, minute, second, nanos): (u32, u32, u32, u32),
) -> MappedLocalTime<DateTime<Zone>> {
  NaiveDate::from_ymd_opt(year, month, day)
    .and_then(|calendar| calendar.and_hms_nano_opt(hour, minute, second, nanos))
    .map_or(MappedLocalTime::None, |wall| zone.resolve_local_datetime(wall))
}

/// Southern-hemisphere test zone with a one-hour fold in April and gap in September.
#[derive(Clone, Copy, Debug)]
#[cfg(test)]
struct DstTester {
  /// The zone's standard offset.
  standard: FixedOffset,
  /// The zone's daylight-saving offset.
  summer:   FixedOffset,
  /// Whether this resolved offset represents daylight-saving time.
  daylight: bool,
}

#[cfg(test)]
impl DstTester {
  /// Prepare UTC+8 and UTC+9 for all constructed and reconstructed readings.
  fn new() -> Option<Self> {
    Some(Self {
      standard: FixedOffset::east_opt(28_800)?,
      summer:   FixedOffset::east_opt(32_400)?,
      daylight: false,
    })
  }
}

#[cfg(test)]
impl Offset for DstTester {
  fn fix(&self) -> FixedOffset {
    if self.daylight { self.summer } else { self.standard }
  }
}

#[cfg(test)]
impl fmt::Display for DstTester {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&self.fix(), formatter)
  }
}

#[cfg(test)]
impl TimeZone for DstTester {
  type Offset = Self;
  type OffsetError = Infallible;

  fn from_offset(offset: &Self::Offset) -> Self {
    *offset
  }

  fn offset_from_local_datetime(&self, local: NaiveDateTime) -> MappedLocalTime<Self::Offset> {
    let fields = (local.month(), local.day(), local.hour());
    let winter = Self {
      daylight: false,
      ..*self
    };
    let summer = Self {
      daylight: true,
      ..*self
    };
    match fields {
      (4, 15, 1) => MappedLocalTime::Ambiguous(summer, winter),
      (9, 15, 2) => MappedLocalTime::None,
      _ if ((4, 15, 2)..(9, 15, 2)).contains(&fields) => MappedLocalTime::Single(winter),
      _ => MappedLocalTime::Single(summer),
    }
  }

  fn offset_from_utc_datetime(&self, utc: NaiveDateTime) -> Result<Self::Offset, Self::OffsetError> {
    // The two local 02:00 transitions occur at 17:00 and 18:00 on the preceding UTC date.
    let utc_hour = (utc.month(), utc.day(), utc.hour());
    Ok(Self {
      daylight: !((4, 14, 17)..(9, 14, 18)).contains(&utc_hour),
      ..*self
    })
  }
}

#[cfg(test)]
mod tests {
  //! Contracts spanning more than one calendar or timezone representation.
  use core::fmt;

  #[cfg(any(feature = "clock", feature = "serde"))]
  use crate::DateTime;
  #[cfg(feature = "clock")]
  use crate::FixedOffset;
  #[cfg(feature = "clock")]
  use crate::Local;
  use crate::Month;
  #[cfg(feature = "clock")]
  use crate::NaiveDate;
  #[cfg(any(feature = "clock", feature = "serde"))]
  use crate::NaiveDateTime;
  #[cfg(feature = "clock")]
  use crate::NaiveTime;
  use crate::OutOfRange;
  #[cfg(any(feature = "clock", feature = "serde"))]
  use crate::Utc;

  /// The rejected conversion and the outcome of writing its user and developer diagnostics.
  type RangeDiagnostic = (Result<Month, OutOfRange>, Option<(fmt::Result, String)>);

  #[test]
  fn invalid_month_number_has_a_range_diagnostic_in_both_formats() -> crate::ComparisonTest<RangeDiagnostic> {
    use core::fmt::Write as _;

    let conversion = Month::try_from(13_u8);
    let diagnostic = conversion.as_ref().err().map(|failure| {
      let mut text = String::new();
      let debug = fmt::from_fn(|formatter| fmt::Debug::fmt(failure, formatter));
      let output = write!(text, "{failure} ({debug})");
      (output, text)
    });
    strict_test_support::ensure_eq(
      (conversion, diagnostic),
      (Err(OutOfRange::new()), Some((Ok(()), String::from("out of range (out of range)")))),
      "out-of-range month conversions give a readable diagnostic in both formatting modes",
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(feature = "clock")]
  fn test_type_sizes() -> crate::ComparisonTest<[usize; 10]> {
    use core::mem::size_of;
    let layouts = [
      size_of::<NaiveDate>(),
      size_of::<Option<NaiveDate>>(),
      size_of::<NaiveTime>(),
      size_of::<Option<NaiveTime>>(),
      size_of::<NaiveDateTime>(),
      size_of::<Option<NaiveDateTime>>(),
      size_of::<DateTime<Utc>>(),
      size_of::<DateTime<FixedOffset>>(),
      size_of::<DateTime<Local>>(),
      size_of::<Option<DateTime<FixedOffset>>>(),
    ];
    strict_test_support::ensure_eq(
      layouts,
      [4, 4, 8, 12, 12, 12, 12, 16, 16, 16],
      "compact public calendar and offset layouts",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// JSON input, expected epoch coordinates and the independent results of the two public serde
  /// adapters.
  #[cfg(feature = "serde")]
  type TimestampRead = (
    serde_json::Value,
    Option<(i64, u32)>,
    serde_json::Result<DateTime<Utc>>,
    serde_json::Result<NaiveDateTime>,
  );

  #[cfg(feature = "serde")]
  #[test]
  fn naive_and_utc_timestamp_adapters_preserve_signed_and_unsigned_inputs() -> crate::PredicateTest<[TimestampRead; 6]> {
    use serde_json::Value;

    use crate::naive::serde as naive;
    use crate::serde as utc;
    let largest = Value::from(u64::MAX);
    let smallest = Value::from(i64::MIN);
    let before_epoch = Value::from(-1);
    let micros = Value::from(1_500_001_u64);
    let cases = [
      (
        largest.clone(),
        Some((18_446_744_073, 709_551_615)),
        utc::ts_nanoseconds::deserialize(&largest),
        naive::ts_nanoseconds::deserialize(&largest),
      ),
      (
        smallest.clone(),
        Some((-9_223_372_037, 145_224_192)),
        utc::ts_nanoseconds::deserialize(&smallest),
        naive::ts_nanoseconds::deserialize(&smallest),
      ),
      (
        before_epoch.clone(),
        Some((-1, 999_000_000)),
        utc::ts_milliseconds::deserialize(&before_epoch),
        naive::ts_milliseconds::deserialize(&before_epoch),
      ),
      (
        micros.clone(),
        Some((1, 500_001_000)),
        utc::ts_microseconds::deserialize(&micros),
        naive::ts_microseconds::deserialize(&micros),
      ),
      (
        largest.clone(),
        None,
        utc::ts_seconds::deserialize(&largest),
        naive::ts_seconds::deserialize(&largest),
      ),
      (
        largest.clone(),
        None,
        utc::ts_microseconds::deserialize(&largest),
        naive::ts_microseconds::deserialize(&largest),
      ),
    ];
    strict_test_support::ensure_that(
      cases,
      "timestamp adapters split unsigned fractions before narrowing and preserve range failures",
      |rows| {
        rows.iter().all(
          |&(_, expected, ref zoned, ref calendar)| match (expected, zoned.as_ref(), calendar.as_ref()) {
            (Some(coordinates), Ok(instant), Ok(day_time)) => {
              (instant.timestamp(), instant.timestamp_subsec_nanos()) == coordinates && instant.naive_utc() == *day_time
            }
            (None, Err(utc_error), Err(naive_error)) => utc_error.is_data() && naive_error.is_data(),
            _ => false,
          },
        )
      },
    )
    .map(drop)
    .map_err(Box::new)
  }
}
