use core::fmt;
use core::marker::PhantomData;
use core::str::FromStr;

use serde::de;
use serde::ser;

use super::DateTime;
use crate::format::SecondsFormat;
use crate::offset::FixedOffset;
#[cfg(feature = "clock")]
use crate::offset::Local;
use crate::offset::TimeZone;
use crate::offset::Utc;

/// Report the original integer when a timestamp does not fit the calendar.
pub(crate) fn invalid_ts<Error: de::Error>(timestamp: impl fmt::Display) -> Error {
  Error::custom(format_args!("value is not a legal timestamp: {timestamp}"))
}

/// Units used by the integer timestamp adapters.
#[derive(Clone, Copy)]
pub(crate) enum TimestampUnit {
  /// One signed or unsigned tick per second.
  Seconds,
  /// One thousand ticks per second.
  Millis,
  /// One million ticks per second.
  Micros,
  /// One billion ticks per second.
  Nanos,
}

impl TimestampUnit {
  /// Unit name used in the native deserializer's expectation.
  const fn name(self) -> &'static str {
    match self {
      Self::Seconds => "seconds",
      Self::Millis => "milliseconds",
      Self::Micros => "microseconds",
      Self::Nanos => "nanoseconds",
    }
  }

  /// Interpret a signed Unix count using the public calendar constructors.
  const fn signed(self, ticks: i64) -> Option<DateTime<Utc>> {
    match self {
      Self::Seconds => DateTime::from_timestamp_secs(ticks),
      Self::Millis => DateTime::from_timestamp_millis(ticks),
      Self::Micros => DateTime::from_timestamp_micros(ticks),
      Self::Nanos => Some(DateTime::from_timestamp_nanos(ticks)),
    }
  }

  /// Split an unsigned count before narrowing it so values above `i64::MAX` can still represent
  /// valid fractional timestamps.
  fn unsigned(self, ticks: u64) -> Option<DateTime<Utc>> {
    let (per_second, nanos_per_tick) = match self {
      Self::Seconds => (1, 1_000_000_000),
      Self::Millis => (1_000, 1_000_000),
      Self::Micros => (1_000_000, 1_000),
      Self::Nanos => (1_000_000_000, 1),
    };
    let seconds = i64::try_from(ticks.div_euclid(per_second)).ok()?;
    let remainder = u32::try_from(ticks.rem_euclid(per_second)).ok()?;
    DateTime::from_timestamp(seconds, remainder.checked_mul(nanos_per_tick)?)
  }

  /// Convert the UTC instant to the signed integer required by the serialization format.
  fn ticks<Error: ser::Error>(self, instant: DateTime<Utc>) -> Result<i64, Error> {
    match self {
      Self::Seconds => Ok(instant.timestamp()),
      Self::Millis => Ok(instant.timestamp_millis()),
      Self::Micros => Ok(instant.timestamp_micros()),
      Self::Nanos => instant
        .timestamp_nanos_opt()
        .ok_or_else(|| Error::custom("value out of range for a timestamp with nanosecond precision")),
    }
  }

  /// Serialize a required timestamp as an i64 with the selected precision.
  pub(crate) fn serialize<Encoder: ser::Serializer>(self, instant: DateTime<Utc>, encoder: Encoder) -> Result<Encoder::Ok, Encoder::Error> {
    encoder.serialize_i64(self.ticks(instant)?)
  }

  /// Preserve Serde's optional wire representation, including for compact binary formats.
  pub(crate) fn serialize_optional<Encoder: ser::Serializer>(
    self,
    instant: Option<DateTime<Utc>>,
    encoder: Encoder,
  ) -> Result<Encoder::Ok, Encoder::Error> {
    match instant {
      Some(stamp) => encoder.serialize_some(&self.ticks::<Encoder::Error>(stamp)?),
      None => encoder.serialize_none(),
    }
  }

  /// Decode optional input with the unit's integer visitor, preserving null and unit
  /// representations.
  pub(crate) fn optional<'de, Decoder: de::Deserializer<'de>, Visitor: de::Visitor<'de>>(
    self,
    decoder: Decoder,
    integer: Visitor,
  ) -> Result<Option<Visitor::Value>, Decoder::Error> {
    decoder.deserialize_option(OptionalTimestamp {
      integer,
      unit: self,
    })
  }
}

/// Implement each exported unit visitor with the same signed and unsigned conversion rules.
macro_rules! timestamp_visitor {
  ($visitor:ident, $unit:ident, $description:literal) => {
    #[doc = $description]
    #[doc(hidden)]
    #[derive(Clone, Copy, Debug)]
    pub struct $visitor;

    impl de::Visitor<'_> for $visitor {
      type Value = DateTime<Utc>;

      fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "a unix timestamp in {}", TimestampUnit::$unit.name())
      }

      fn visit_i64<Error: de::Error>(self, ticks: i64) -> Result<Self::Value, Error> {
        TimestampUnit::$unit.signed(ticks).ok_or_else(|| invalid_ts(ticks))
      }

      fn visit_u64<Error: de::Error>(self, ticks: u64) -> Result<Self::Value, Error> {
        TimestampUnit::$unit.unsigned(ticks).ok_or_else(|| invalid_ts(ticks))
      }
    }
  };
}

timestamp_visitor!(SecondsTimestampVisitor, Seconds, "Decodes seconds since the Unix epoch.");
timestamp_visitor!(MilliSecondsTimestampVisitor, Millis, "Decodes milliseconds since the Unix epoch.");
timestamp_visitor!(MicroSecondsTimestampVisitor, Micros, "Decodes microseconds since the Unix epoch.");
timestamp_visitor!(NanoSecondsTimestampVisitor, Nanos, "Decodes nanoseconds since the Unix epoch.");

/// Project an integer timestamp onto the UTC calendar without changing the naive adapter's expected
/// input.
pub(crate) struct NaiveTimestamp<Visitor>(pub(crate) Visitor);

impl<'de, Visitor: de::Visitor<'de, Value = DateTime<Utc>>> de::Visitor<'de> for NaiveTimestamp<Visitor> {
  type Value = crate::NaiveDateTime;

  fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str("a unix timestamp")
  }

  fn visit_i64<Error: de::Error>(self, ticks: i64) -> Result<Self::Value, Error> {
    self.0.visit_i64(ticks).map(|instant| instant.naive_utc())
  }

  fn visit_u64<Error: de::Error>(self, ticks: u64) -> Result<Self::Value, Error> {
    self.0.visit_u64(ticks).map(|instant| instant.naive_utc())
  }
}

/// Optional serde representation of either the naive or the timezone-aware integer visitor.
struct OptionalTimestamp<Visitor> {
  /// The visitor used when the input contains an integer.
  integer: Visitor,
  /// Unit described on a type mismatch.
  unit:    TimestampUnit,
}

impl<'de, Visitor: de::Visitor<'de>> de::Visitor<'de> for OptionalTimestamp<Visitor> {
  type Value = Option<Visitor::Value>;

  fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(formatter, "a unix timestamp in {} or none", self.unit.name())
  }

  fn visit_some<Decoder: de::Deserializer<'de>>(self, decoder: Decoder) -> Result<Self::Value, Decoder::Error> {
    decoder.deserialize_i64(self.integer).map(Some)
  }

  fn visit_none<Error: de::Error>(self) -> Result<Self::Value, Error> {
    Ok(None)
  }

  fn visit_unit<Error: de::Error>(self) -> Result<Self::Value, Error> {
    Ok(None)
  }
}

/// Serialize to an RFC 3339 formatted string
///
/// As an extension to RFC 3339 this can serialize `DateTime`s outside the range of 0-9999 years
/// using an ISO 8601 syntax (which prepends an `-` or `+`).
///
/// See [the `serde` module](crate::serde) for alternate serializations.
impl<Tz: TimeZone> ser::Serialize for DateTime<Tz> {
  fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    serializer.collect_str(&self.display_rfc3339(SecondsFormat::AutoSi, true))
  }
}

/// Serde string visitor for a calendar type's public parser.
struct CalendarText<Reading> {
  /// Expected input used by the deserializer's type errors.
  expected: &'static str,
  /// The calendar type produced by parsing a string.
  reading:  PhantomData<fn() -> Reading>,
}

impl<Reading: FromStr<Err: fmt::Display>> de::Visitor<'_> for CalendarText<Reading> {
  type Value = Reading;

  fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str(self.expected)
  }

  fn visit_str<Error>(self, input: &str) -> Result<Self::Value, Error>
  where
    Error: de::Error,
  {
    input.parse().map_err(Error::custom)
  }
}

/// Decode a string through the selected calendar type's parser, including in binary formats.
pub(crate) fn read_calendar_text<'de, Reading: FromStr<Err: fmt::Display>, Decoder: de::Deserializer<'de>>(
  decoder: Decoder,
  expected: &'static str,
) -> Result<Reading, Decoder::Error> {
  decoder.deserialize_str(CalendarText {
    expected,
    reading: PhantomData,
  })
}

/// Use the type's calendar parser and its selected display spelling for Serde strings.
macro_rules! calendar_text_serde {
  ($(#[$metadata:meta])* $target:ty, $expected:literal, |$reading:ident| $display:expr) => {
    $(#[$metadata])*
    impl ::serde::Serialize for $target {
      fn serialize<Encoder: ::serde::Serializer>(&self, encoder: Encoder) -> Result<Encoder::Ok, Encoder::Error> {
        let $reading = self;
        encoder.collect_str($display)
      }
    }

    impl<'de> ::serde::Deserialize<'de> for $target {
      fn deserialize<Decoder: ::serde::Deserializer<'de>>(decoder: Decoder) -> Result<Self, Decoder::Error> {
        $crate::serde::read_calendar_text(decoder, $expected)
      }
    }
  };
}

pub(crate) use calendar_text_serde;

/// Deserialize an RFC 3339 formatted string into a `DateTime<FixedOffset>`
///
/// As an extension to RFC 3339 this can deserialize to `DateTime`s outside the range of 0-9999
/// years using an ISO 8601 syntax (which prepends an `-` or `+`).
///
/// See [the `serde` module](crate::serde) for alternate deserialization formats.
impl<'de> de::Deserialize<'de> for DateTime<FixedOffset> {
  fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
  where
    D: de::Deserializer<'de>,
  {
    read_calendar_text(deserializer, "an RFC 3339 formatted date and time string")
  }
}

/// Deserialize an RFC 3339 formatted string into a `DateTime<Utc>`
///
/// If the value contains an offset from UTC that is not zero, the value will be converted to UTC.
///
/// As an extension to RFC 3339 this can deserialize to `DateTime`s outside the range of 0-9999
/// years using an ISO 8601 syntax (which prepends an `-` or `+`).
///
/// See [the `serde` module](crate::serde) for alternate deserialization formats.
impl<'de> de::Deserialize<'de> for DateTime<Utc> {
  fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
  where
    D: de::Deserializer<'de>,
  {
    DateTime::<FixedOffset>::deserialize(deserializer).map(Self::from)
  }
}

/// Deserialize an RFC 3339 formatted string into a `DateTime<Local>`
///
/// The value will remain the same instant in UTC, but the offset will be recalculated to match
/// that of the `Local` platform time zone.
///
/// As an extension to RFC 3339 this can deserialize to `DateTime`s outside the range of 0-9999
/// years using an ISO 8601 syntax (which prepends an `-` or `+`).
///
/// See [the `serde` module](crate::serde) for alternate deserialization formats.
#[cfg(feature = "clock")]
impl<'de> de::Deserialize<'de> for DateTime<Local> {
  fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
  where
    D: de::Deserializer<'de>,
  {
    let instant = DateTime::<FixedOffset>::deserialize(deserializer)?;
    Self::try_from(instant).map_err(de::Error::custom)
  }
}

/// Ser/de to/from timestamps in nanoseconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// # use chrono::{DateTime, Utc, NaiveDate};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::serde::ts_nanoseconds;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_nanoseconds")]
///   time: DateTime<Utc>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
///   .and_then(|date| date.and_hms_nano_opt(2, 4, 59, 918_355_733))
///   .map(|wall| wall.and_utc());
/// let encoded = time.map(|time| {
///   serde_json::to_string(&S {
///     time,
///   })
/// });
/// let decoded = encoded
///   .as_ref()
///   .and_then(|result| result.as_ref().ok())
///   .map(|text| serde_json::from_str::<S>(text).map(|record| record.time));
/// strict_test_support::ensure_that(
///   (encoded, decoded),
///   "nanosecond timestamp round trip",
///   |(wire, decoded)| {
///     wire.as_ref().is_some_and(|result| {
///       result.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355733}"#)
///     }) && decoded
///       .as_ref()
///       .is_some_and(|result| result.as_ref().is_ok_and(|instant| Some(*instant) == time))
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_nanoseconds {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use super::NanoSecondsTimestampVisitor;
  use super::TimestampUnit;
  use crate::DateTime;
  use crate::Utc;

  /// Serialize a UTC datetime into an integer number of nanoseconds since the epoch
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Errors
  ///
  /// An `i64` with nanosecond precision can span a range of ~584 years. This function returns an
  /// error on an out of range `DateTime`.
  ///
  /// The dates that can be represented as nanoseconds are between 1677-09-21T00:12:44.0 and
  /// 2262-04-11T23:47:16.854775804.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc, NaiveDate};
  /// # use serde_derive::Serialize;
  /// use chrono::serde::ts_nanoseconds::serialize as to_nano_ts;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_nano_ts")]
  ///   time: DateTime<Utc>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
  ///   .and_then(|date| date.and_hms_nano_opt(2, 4, 59, 918_355_733));
  /// let encoded = time.map(|wall| {
  ///   serde_json::to_string(&S {
  ///     time: wall.and_utc(),
  ///   })
  /// });
  /// let beyond = NaiveDate::from_ymd_opt(2262, 4, 12).and_then(|date| date.and_hms_opt(0, 0, 0));
  /// let rejected = beyond.map(|wall| {
  ///   serde_json::to_string(&S {
  ///     time: wall.and_utc(),
  ///   })
  /// });
  /// strict_test_support::ensure_that(
  ///   (encoded, rejected),
  ///   "encode the full UTC nanosecond count and reject an instant beyond the wire range",
  ///   |(within_range, outside_range)| {
  ///     within_range.as_ref().is_some_and(|result| {
  ///       result.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355733}"#)
  ///     }) && outside_range.as_ref().is_some_and(Result::is_err)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of UTC timestamps as nanoseconds"
  )]
  pub fn serialize<S>(dt: &impl Borrow<DateTime<Utc>>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    TimestampUnit::Nanos.serialize(*dt.borrow(), serializer)
  }

  /// Deserialize a [`DateTime`] from a nanosecond timestamp
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Errors
  ///
  /// Returns the decoder's error if it cannot read an integer timestamp.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc};
  /// # use serde_derive::Deserialize;
  /// use chrono::serde::ts_nanoseconds::deserialize as from_nano_ts;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_nano_ts")]
  ///   time: DateTime<Utc>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings =
  ///   [r#"{"time":1526522699918355733}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected = [1_526_522_699_918_355_733, -1].map(DateTime::from_timestamp_nanos);
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "read signed nanoseconds around the epoch",
  ///   |results| {
  ///     results
  ///       .iter()
  ///       .zip(expected)
  ///       .all(|(result, instant)| result.as_ref().is_ok_and(|record| record.time == instant))
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<DateTime<Utc>, Decoder::Error> {
    decoder.deserialize_i64(NanoSecondsTimestampVisitor)
  }
}

/// Ser/de to/from optional timestamps in nanoseconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// # use chrono::{DateTime, Utc, NaiveDate};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::serde::ts_nanoseconds_option;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_nanoseconds_option")]
///   time: Option<DateTime<Utc>>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
///   .and_then(|date| date.and_hms_nano_opt(2, 4, 59, 918_355_733))
///   .map(|wall| wall.and_utc());
/// let encoded = serde_json::to_string(&S {
///   time,
/// });
/// let decoded = encoded
///   .as_ref()
///   .ok()
///   .map(|text| serde_json::from_str::<S>(text).map(|record| record.time));
/// strict_test_support::ensure_that(
///   (encoded, decoded),
///   "optional nanosecond timestamp round trip",
///   |(wire, decoded)| {
///     wire.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355733}"#)
///       && decoded
///         .as_ref()
///         .is_some_and(|result| result.as_ref().is_ok_and(|instant| *instant == time))
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_nanoseconds_option {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use super::NanoSecondsTimestampVisitor;
  use super::TimestampUnit;
  use crate::DateTime;
  use crate::Utc;

  /// Serialize a UTC datetime into an integer number of nanoseconds since the epoch or none
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Errors
  ///
  /// An `i64` with nanosecond precision can span a range of ~584 years. This function returns an
  /// error on an out of range `DateTime`.
  ///
  /// The dates that can be represented as nanoseconds are between 1677-09-21T00:12:44.0 and
  /// 2262-04-11T23:47:16.854775804.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc, NaiveDate};
  /// # use serde_derive::Serialize;
  /// use chrono::serde::ts_nanoseconds_option::serialize as to_nano_tsopt;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_nano_tsopt")]
  ///   time: Option<DateTime<Utc>>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
  ///   .and_then(|date| date.and_hms_nano_opt(2, 4, 59, 918_355_733))
  ///   .map(|wall| wall.and_utc());
  /// let encoded = serde_json::to_string(&S {
  ///   time,
  /// });
  /// strict_test_support::ensure_that(
  ///   encoded,
  ///   "a present timestamp encodes as an integer",
  ///   |wire| wire.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355733}"#),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  pub fn serialize<S>(opt: &impl Borrow<Option<DateTime<Utc>>>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    TimestampUnit::Nanos.serialize_optional(*opt.borrow(), serializer)
  }

  /// Deserialize a `DateTime` from a nanosecond timestamp or none
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc};
  /// # use serde_derive::Deserialize;
  /// use chrono::serde::ts_nanoseconds_option::deserialize as from_nano_tsopt;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_nano_tsopt")]
  ///   time: Option<DateTime<Utc>>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let parsed = serde_json::from_str::<S>(r#"{"time":1526522699918355733}"#);
  /// strict_test_support::ensure_that(parsed, "read a present nanosecond timestamp", |result| {
  ///   result.as_ref().is_ok_and(|record| {
  ///     record.time == Some(DateTime::from_timestamp_nanos(1_526_522_699_918_355_733))
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the decoder's error if a present value cannot be read as an integer nanosecond count.
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<Option<DateTime<Utc>>, Decoder::Error> {
    TimestampUnit::Nanos.optional(decoder, NanoSecondsTimestampVisitor)
  }
}

/// Ser/de to/from timestamps in microseconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// # use chrono::{DateTime, Utc, NaiveDate};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::serde::ts_microseconds;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_microseconds")]
///   time: DateTime<Utc>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
///   .and_then(|date| date.and_hms_micro_opt(2, 4, 59, 918_355))
///   .map(|wall| wall.and_utc());
/// let encoded = time.map(|time| {
///   serde_json::to_string(&S {
///     time,
///   })
/// });
/// let decoded = encoded
///   .as_ref()
///   .and_then(|result| result.as_ref().ok())
///   .map(|text| serde_json::from_str::<S>(text).map(|record| record.time));
/// strict_test_support::ensure_that(
///   (encoded, decoded),
///   "microsecond timestamp round trip",
///   |(wire, decoded)| {
///     wire.as_ref().is_some_and(|result| {
///       result.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355}"#)
///     }) && decoded
///       .as_ref()
///       .is_some_and(|result| result.as_ref().is_ok_and(|instant| Some(*instant) == time))
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_microseconds {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use super::MicroSecondsTimestampVisitor;
  use super::TimestampUnit;
  use crate::DateTime;
  use crate::Utc;

  /// Serialize a UTC datetime into an integer number of microseconds since the epoch
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc, NaiveDate};
  /// # use serde_derive::Serialize;
  /// use chrono::serde::ts_microseconds::serialize as to_micro_ts;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_micro_ts")]
  ///   time: DateTime<Utc>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time =
  ///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_micro_opt(2, 4, 59, 918_355));
  /// let encoded = time.map(|wall| {
  ///   serde_json::to_string(&S {
  ///     time: wall.and_utc(),
  ///   })
  /// });
  /// strict_test_support::ensure_that(encoded, "serialize the microsecond count", |reading| {
  ///   reading.as_ref().is_some_and(|result| {
  ///     result.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355}"#)
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the serializer's error if it cannot write the signed microsecond count.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of UTC timestamps as microseconds"
  )]
  pub fn serialize<S>(dt: &impl Borrow<DateTime<Utc>>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    TimestampUnit::Micros.serialize(*dt.borrow(), serializer)
  }

  /// Deserialize a `DateTime` from a microsecond timestamp
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc};
  /// # use serde_derive::Deserialize;
  /// use chrono::serde::ts_microseconds::deserialize as from_micro_ts;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_micro_ts")]
  ///   time: DateTime<Utc>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings = [r#"{"time":1526522699918355}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected = [1_526_522_699_918_355_000, -1_000].map(DateTime::from_timestamp_nanos);
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "read signed microseconds around the epoch",
  ///   |results| {
  ///     results
  ///       .iter()
  ///       .zip(expected)
  ///       .all(|(result, instant)| result.as_ref().is_ok_and(|record| record.time == instant))
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the decoder's error for invalid input or a microsecond count outside the calendar
  /// range.
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<DateTime<Utc>, Decoder::Error> {
    decoder.deserialize_i64(MicroSecondsTimestampVisitor)
  }
}

/// Ser/de to/from optional timestamps in microseconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// # use chrono::{DateTime, Utc, NaiveDate};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::serde::ts_microseconds_option;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_microseconds_option")]
///   time: Option<DateTime<Utc>>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
///   .and_then(|date| date.and_hms_micro_opt(2, 4, 59, 918_355))
///   .map(|wall| wall.and_utc());
/// let encoded = serde_json::to_string(&S {
///   time,
/// });
/// let decoded = encoded
///   .as_ref()
///   .ok()
///   .map(|text| serde_json::from_str::<S>(text).map(|record| record.time));
/// strict_test_support::ensure_that(
///   (encoded, decoded),
///   "optional microsecond timestamp round trip",
///   |(wire, decoded)| {
///     wire.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355}"#)
///       && decoded
///         .as_ref()
///         .is_some_and(|result| result.as_ref().is_ok_and(|instant| *instant == time))
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_microseconds_option {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use super::MicroSecondsTimestampVisitor;
  use super::TimestampUnit;
  use crate::DateTime;
  use crate::Utc;

  /// Serialize a UTC datetime into an integer number of microseconds since the epoch or none
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc, NaiveDate};
  /// # use serde_derive::Serialize;
  /// use chrono::serde::ts_microseconds_option::serialize as to_micro_tsopt;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_micro_tsopt")]
  ///   time: Option<DateTime<Utc>>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
  ///   .and_then(|date| date.and_hms_micro_opt(2, 4, 59, 918_355))
  ///   .map(|wall| wall.and_utc());
  /// let encoded = serde_json::to_string(&S {
  ///   time,
  /// });
  /// strict_test_support::ensure_that(
  ///   encoded,
  ///   "a present microsecond timestamp encodes as an integer",
  ///   |wire| wire.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355}"#),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the serializer's error if it cannot write the optional microsecond count.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of optional UTC timestamps as microseconds"
  )]
  pub fn serialize<S>(opt: &impl Borrow<Option<DateTime<Utc>>>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    TimestampUnit::Micros.serialize_optional(*opt.borrow(), serializer)
  }

  /// Deserialize a `DateTime` from a microsecond timestamp or none
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc};
  /// # use serde_derive::Deserialize;
  /// use chrono::serde::ts_microseconds_option::deserialize as from_micro_tsopt;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_micro_tsopt")]
  ///   time: Option<DateTime<Utc>>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let parsed = serde_json::from_str::<S>(r#"{"time":1526522699918355}"#);
  /// strict_test_support::ensure_that(parsed, "read a present microsecond timestamp", |result| {
  ///   result.as_ref().is_ok_and(|record| {
  ///     record.time == Some(DateTime::from_timestamp_nanos(1_526_522_699_918_355_000))
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the decoder's error if a present value is invalid or exceeds the representable
  /// microsecond range.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde decoding of optional UTC timestamps encoded as microseconds"
  )]
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<Option<DateTime<Utc>>, Decoder::Error> {
    TimestampUnit::Micros.optional(decoder, MicroSecondsTimestampVisitor)
  }
}

/// Ser/de to/from timestamps in milliseconds
///
/// Intended for use with `serde`s `with` attribute.
///
/// # Example
///
/// ```rust
/// # use chrono::{DateTime, Utc, NaiveDate};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::serde::ts_milliseconds;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_milliseconds")]
///   time: DateTime<Utc>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
///   .and_then(|date| date.and_hms_milli_opt(2, 4, 59, 918))
///   .map(|wall| wall.and_utc());
/// let encoded = time.map(|time| {
///   serde_json::to_string(&S {
///     time,
///   })
/// });
/// let decoded = encoded
///   .as_ref()
///   .and_then(|result| result.as_ref().ok())
///   .map(|text| serde_json::from_str::<S>(text).map(|record| record.time));
/// strict_test_support::ensure_that(
///   (encoded, decoded),
///   "millisecond timestamp round trip",
///   |(wire, decoded)| {
///     wire.as_ref().is_some_and(|result| {
///       result.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918}"#)
///     }) && decoded
///       .as_ref()
///       .is_some_and(|result| result.as_ref().is_ok_and(|instant| Some(*instant) == time))
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_milliseconds {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use super::MilliSecondsTimestampVisitor;
  use super::TimestampUnit;
  use crate::DateTime;
  use crate::Utc;

  /// Serialize a UTC datetime into an integer number of milliseconds since the epoch
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc, NaiveDate};
  /// # use serde_derive::Serialize;
  /// use chrono::serde::ts_milliseconds::serialize as to_milli_ts;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_milli_ts")]
  ///   time: DateTime<Utc>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time =
  ///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_milli_opt(2, 4, 59, 918));
  /// let encoded = time.map(|wall| {
  ///   serde_json::to_string(&S {
  ///     time: wall.and_utc(),
  ///   })
  /// });
  /// strict_test_support::ensure_that(encoded, "serialize the millisecond count", |reading| {
  ///   reading
  ///     .as_ref()
  ///     .is_some_and(|result| result.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918}"#))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the serializer's error if it cannot write the signed millisecond count.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of UTC timestamps as milliseconds"
  )]
  pub fn serialize<S>(dt: &impl Borrow<DateTime<Utc>>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    TimestampUnit::Millis.serialize(*dt.borrow(), serializer)
  }

  /// Deserialize a `DateTime` from a millisecond timestamp
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc};
  /// # use serde_derive::Deserialize;
  /// use chrono::serde::ts_milliseconds::deserialize as from_milli_ts;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_milli_ts")]
  ///   time: DateTime<Utc>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings = [r#"{"time":1526522699918}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected = [1_526_522_699_918_000_000, -1_000_000].map(DateTime::from_timestamp_nanos);
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "read signed milliseconds around the epoch",
  ///   |results| {
  ///     results
  ///       .iter()
  ///       .zip(expected)
  ///       .all(|(result, instant)| result.as_ref().is_ok_and(|record| record.time == instant))
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the decoder's error for invalid input or a millisecond count outside the calendar
  /// range.
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<DateTime<Utc>, Decoder::Error> {
    decoder.deserialize_i64(MilliSecondsTimestampVisitor)
  }
}

/// Ser/de to/from optional timestamps in milliseconds
///
/// Intended for use with `serde`s `with` attribute.
///
/// # Example
///
/// ```rust
/// # use chrono::{DateTime, Utc, NaiveDate};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::serde::ts_milliseconds_option;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_milliseconds_option")]
///   time: Option<DateTime<Utc>>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
///   .and_then(|date| date.and_hms_milli_opt(2, 4, 59, 918))
///   .map(|wall| wall.and_utc());
/// let encoded = serde_json::to_string(&S {
///   time,
/// });
/// let decoded = encoded
///   .as_ref()
///   .ok()
///   .map(|text| serde_json::from_str::<S>(text).map(|record| record.time));
/// strict_test_support::ensure_that(
///   (encoded, decoded),
///   "optional millisecond timestamp round trip",
///   |(wire, decoded)| {
///     wire.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918}"#)
///       && decoded
///         .as_ref()
///         .is_some_and(|result| result.as_ref().is_ok_and(|instant| *instant == time))
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_milliseconds_option {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use super::MilliSecondsTimestampVisitor;
  use super::TimestampUnit;
  use crate::DateTime;
  use crate::Utc;

  /// Serialize a UTC datetime into an integer number of milliseconds since the epoch or none
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc, NaiveDate};
  /// # use serde_derive::Serialize;
  /// use chrono::serde::ts_milliseconds_option::serialize as to_milli_tsopt;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_milli_tsopt")]
  ///   time: Option<DateTime<Utc>>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
  ///   .and_then(|date| date.and_hms_milli_opt(2, 4, 59, 918))
  ///   .map(|wall| wall.and_utc());
  /// let encoded = serde_json::to_string(&S {
  ///   time,
  /// });
  /// strict_test_support::ensure_that(
  ///   encoded,
  ///   "a present millisecond timestamp encodes as an integer",
  ///   |wire| wire.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918}"#),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the serializer's error if it cannot write the optional millisecond count.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of optional UTC timestamps as milliseconds"
  )]
  pub fn serialize<S>(opt: &impl Borrow<Option<DateTime<Utc>>>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    TimestampUnit::Millis.serialize_optional(*opt.borrow(), serializer)
  }

  /// Deserialize a `DateTime` from a millisecond timestamp or none
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc};
  /// # use serde_derive::Deserialize;
  /// use chrono::serde::ts_milliseconds_option::deserialize as from_milli_tsopt;
  ///
  /// #[derive(Deserialize, PartialEq, Debug)]
  /// #[serde(untagged)]
  /// enum E<T> {
  ///   V(T),
  /// }
  ///
  /// #[derive(Deserialize, PartialEq, Debug)]
  /// struct S {
  ///   #[serde(default, deserialize_with = "from_milli_tsopt")]
  ///   time: Option<DateTime<Utc>>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let parsed =
  ///   [r#"{"time":1526522699918}"#, r#"{"time":null}"#, "{}"].map(serde_json::from_str::<E<S>>);
  /// let expected = [Some(DateTime::from_timestamp_nanos(1_526_522_699_918_000_000)), None, None];
  /// strict_test_support::ensure_that(
  ///   parsed,
  ///   "untagged input handles present, null, and missing timestamps",
  ///   |results| {
  ///     results.iter().zip(expected).all(|(result, time)| {
  ///       result.as_ref().is_ok_and(|record| {
  ///         record
  ///           == &E::V(S {
  ///             time,
  ///           })
  ///       })
  ///     })
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the decoder's error if a present value is invalid or exceeds the representable
  /// millisecond range.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde decoding of optional UTC timestamps encoded as milliseconds"
  )]
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<Option<DateTime<Utc>>, Decoder::Error> {
    TimestampUnit::Millis.optional(decoder, MilliSecondsTimestampVisitor)
  }
}

/// Ser/de to/from timestamps in seconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// use chrono::DateTime;
/// use chrono::Utc;
/// use chrono::serde::ts_seconds;
/// # use serde_derive::{Deserialize, Serialize};
/// #[derive(Debug, Deserialize, Serialize)]
/// struct Event {
///   #[serde(with = "ts_seconds")]
///   time: DateTime<Utc>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let event = Event {
///   time: DateTime::from_timestamp_nanos(1_431_684_000_000_000_000),
/// };
/// let wire = serde_json::to_string(&event).map(|text| {
///   let reading = serde_json::from_str::<Event>(&text);
///   (text, reading)
/// });
/// strict_test_support::ensure_that(wire, "seconds round trip through JSON", |output| {
///   output.as_ref().is_ok_and(|(text, reading)| {
///     text == r#"{"time":1431684000}"#
///       && reading.as_ref().is_ok_and(|decoded| decoded.time == event.time)
///   })
/// })
/// .map(drop)
/// # }
/// ```
pub mod ts_seconds {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use super::SecondsTimestampVisitor;
  use super::TimestampUnit;
  use crate::DateTime;
  use crate::Utc;

  /// Serialize a UTC datetime into an integer number of seconds since the epoch
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// use chrono::DateTime;
  /// use chrono::Utc;
  /// use chrono::serde::ts_seconds::serialize as to_seconds;
  /// # use serde_derive::Serialize;
  /// #[derive(Serialize)]
  /// struct Event {
  ///   #[serde(serialize_with = "to_seconds")]
  ///   time: DateTime<Utc>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let event = Event {
  ///   time: DateTime::from_timestamp_nanos(1_431_684_000_000_000_000),
  /// };
  /// let wire = serde_json::to_string(&event);
  /// strict_test_support::ensure_that(wire, "seconds on the wire", |encoded| {
  ///   encoded.as_deref().is_ok_and(|text| text == r#"{"time":1431684000}"#)
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the serializer's error if it cannot write the signed Unix second count.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of UTC timestamps as seconds"
  )]
  pub fn serialize<S>(dt: &impl Borrow<DateTime<Utc>>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    TimestampUnit::Seconds.serialize(*dt.borrow(), serializer)
  }

  /// Deserialize a `DateTime` from a seconds timestamp
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc};
  /// # use serde_derive::Deserialize;
  /// use chrono::serde::ts_seconds::deserialize as from_ts;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_ts")]
  ///   time: DateTime<Utc>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let parsed = serde_json::from_str::<S>(r#"{"time":1431684000}"#);
  /// strict_test_support::ensure_that(parsed, "whole seconds from the epoch", |result| {
  ///   result
  ///     .as_ref()
  ///     .is_ok_and(|record| record.time == DateTime::from_timestamp_nanos(1_431_684_000_000_000_000))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the decoder's error for invalid input or Unix seconds outside the calendar range.
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<DateTime<Utc>, Decoder::Error> {
    decoder.deserialize_i64(SecondsTimestampVisitor)
  }
}

/// Ser/de to/from optional timestamps in seconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// use chrono::DateTime;
/// use chrono::Utc;
/// use chrono::serde::ts_seconds_option;
/// # use serde_derive::{Deserialize, Serialize};
/// #[derive(Debug, Deserialize, Serialize)]
/// struct Event {
///   #[serde(with = "ts_seconds_option")]
///   time: Option<DateTime<Utc>>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let event = Event {
///   time: DateTime::from_timestamp_secs(1_431_684_000),
/// };
/// let wire = serde_json::to_string(&event).map(|text| {
///   let reading = serde_json::from_str::<Event>(&text);
///   (text, reading)
/// });
/// strict_test_support::ensure_that(wire, "seconds round trip through JSON", |output| {
///   output.as_ref().is_ok_and(|(text, reading)| {
///     text == r#"{"time":1431684000}"#
///       && reading.as_ref().is_ok_and(|decoded| decoded.time == event.time)
///   })
/// })
/// .map(drop)
/// # }
/// ```
pub mod ts_seconds_option {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use super::SecondsTimestampVisitor;
  use super::TimestampUnit;
  use crate::DateTime;
  use crate::Utc;

  /// Serialize a UTC datetime into an integer number of seconds since the epoch or none
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// use chrono::DateTime;
  /// use chrono::Utc;
  /// use chrono::serde::ts_seconds_option::serialize as to_seconds;
  /// # use serde_derive::Serialize;
  /// #[derive(Serialize)]
  /// struct Event {
  ///   #[serde(serialize_with = "to_seconds")]
  ///   time: Box<Option<DateTime<Utc>>>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings = [DateTime::from_timestamp_secs(1_431_684_000), None].map(|time| {
  ///   serde_json::to_string(&Event {
  ///     time: Box::new(time),
  ///   })
  /// });
  /// strict_test_support::ensure_that(
  ///   readings,
  ///   "a borrowed optional timestamp preserves null",
  ///   |[present, absent]| {
  ///     present.as_deref().is_ok_and(|text| text == r#"{"time":1431684000}"#)
  ///       && absent.as_deref().is_ok_and(|text| text == r#"{"time":null}"#)
  ///   },
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the serializer's error if it cannot write the optional Unix second count.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of optional UTC timestamps as seconds"
  )]
  pub fn serialize<S>(opt: &impl Borrow<Option<DateTime<Utc>>>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: ser::Serializer,
  {
    TimestampUnit::Seconds.serialize_optional(*opt.borrow(), serializer)
  }

  /// Deserialize a `DateTime` from a seconds timestamp or none
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, Utc};
  /// # use serde_derive::Deserialize;
  /// use chrono::serde::ts_seconds_option::deserialize as from_tsopt;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_tsopt")]
  ///   time: Option<DateTime<Utc>>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let parsed = serde_json::from_str::<S>(r#"{"time":1431684000}"#);
  /// strict_test_support::ensure_that(parsed, "read a present second timestamp", |result| {
  ///   result.as_ref().is_ok_and(|record| {
  ///     record.time == Some(DateTime::from_timestamp_nanos(1_431_684_000_000_000_000))
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the decoder's error if a present value is invalid or lies outside the calendar range.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde decoding of optional UTC timestamps encoded as seconds"
  )]
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<Option<DateTime<Utc>>, Decoder::Error> {
    TimestampUnit::Seconds.optional(decoder, SecondsTimestampVisitor)
  }
}

#[cfg(test)]
use serde_json::Value;
#[cfg(test)]
use serde_json::error::Category;
#[cfg(test)]
use serde_json::value::Serializer;

/// Source spelling, expected calendar entry, and native decoder outcome.
#[cfg(test)]
type CalendarDecodings<Entry> = Vec<(&'static str, Result<Option<Entry>, Category>, serde_json::Result<Entry>)>;

/// A rejected case retains both valid-name and invalid-name observations.
#[cfg(test)]
pub(crate) type CalendarDecodingFailure<Entry> = strict_test_support::PredicateFailure<CalendarDecodings<Entry>>;

/// Original calendar entry, its expected JSON spelling, and the serializer's native result.
#[cfg(test)]
type CalendarEncodings<Entry> = Vec<(Option<Entry>, &'static str, Option<serde_json::Result<String>>)>;

/// A failing table of serialized calendar names.
#[cfg(test)]
pub(crate) type CalendarEncodingFailure<Entry> = strict_test_support::PredicateFailure<CalendarEncodings<Entry>>;

/// Check alternate JSON spellings of the same calendar name. A well-formed string with
/// an unknown name is a data error, while malformed JSON fails before name resolution.
#[cfg(test)]
pub(crate) fn check_calendar_name_aliases<Entry: de::DeserializeOwned + Copy + PartialEq>(
  aliases: &[(Entry, &[&'static str])],
  unknown_names: impl IntoIterator<Item = &'static str>,
  malformed_json: &'static str,
) -> Result<CalendarDecodings<Entry>, CalendarDecodingFailure<Entry>> {
  use core::iter::once;

  let accepted = aliases
    .iter()
    .flat_map(|&(entry, names)| names.iter().copied().map(move |name| (name, entry)));
  let rejected = unknown_names
    .into_iter()
    .map(|name| (name, Category::Data))
    .chain(once((malformed_json, Category::Syntax)));
  check_calendar_decoding(accepted, rejected)
}

/// Exercise the actual calendar name serializer and retain every spelling and result.
#[cfg(test)]
pub(crate) fn check_calendar_encoding<Entry: ser::Serialize>(
  cases: impl IntoIterator<Item = (impl Into<Option<Entry>>, &'static str)>,
) -> Result<CalendarEncodings<Entry>, CalendarEncodingFailure<Entry>> {
  let readings = cases
    .into_iter()
    .map(|(entry, expected)| {
      let source = entry.into();
      let encoded = source.as_ref().map(serde_json::to_string);
      (source, expected, encoded)
    })
    .collect();
  strict_test_support::ensure_that(
    readings,
    "calendar values serialize with the expected JSON spelling",
    |rows: &CalendarEncodings<Entry>| {
      rows
        .iter()
        .all(|&(_, expected, ref encoded)| matches!(*encoded, Some(Ok(ref text)) if text == expected))
    },
  )
}

/// Exercise accepted spellings and malformed input through the actual serde decoder.
#[cfg(test)]
pub(crate) fn check_calendar_decoding<Entry: de::DeserializeOwned + PartialEq>(
  accepted: impl IntoIterator<Item = (&'static str, impl Into<Option<Entry>>)>,
  rejected: impl IntoIterator<Item = (&'static str, Category)>,
) -> Result<CalendarDecodings<Entry>, CalendarDecodingFailure<Entry>> {
  let cases: CalendarDecodings<Entry> = accepted
    .into_iter()
    .map(|(input, expected)| (input, Ok(expected.into())))
    .chain(rejected.into_iter().map(|(input, category)| (input, Err(category))))
    .map(|(input, expected)| (input, expected, serde_json::from_str(input)))
    .collect();
  strict_test_support::ensure_that(
    cases,
    "calendar spellings decode to their native value or the expected JSON error",
    |readings| {
      readings.iter().all(|sample| match (sample.1.as_ref(), sample.2.as_ref()) {
        (Ok(wanted), Ok(decoded)) => wanted.as_ref() == Some(decoded),
        (Err(category), Err(error)) => error.classify() == *category,
        _ => false,
      })
    },
  )
}

/// A timestamp adapter's public entry points specialized to JSON values.
#[cfg(test)]
type JsonTimestampCodec<Reading> = (
  fn(&Reading, Serializer) -> serde_json::Result<Value>,
  fn(Value) -> serde_json::Result<Reading>,
);

/// Encoder input, reference wire value, expected decoded reading, and malformed input.
#[cfg(test)]
type TimestampValues<Reading> = (Reading, Value, Reading, Value);

/// Serialization, successful decoding, and malformed decoding outcomes.
#[cfg(test)]
type TimestampOutcomes<Reading> = (serde_json::Result<Value>, serde_json::Result<Reading>, serde_json::Result<Reading>);

/// An adapter's precision label, reference values, and actual outcomes.
#[cfg(test)]
pub(crate) type TimestampWire<Reading> = (&'static str, TimestampValues<Reading>, TimestampOutcomes<Reading>);

/// The adapter's specification and the source and target values for the check.
#[cfg(test)]
type TimestampCase<Reading> = (&'static str, JsonTimestampCodec<Reading>, Reading, Value, Reading);

/// Test exact wire values in both directions without erasing failures or precision loss.
#[cfg(test)]
fn check_timestamp_wires<Reading: PartialEq>(
  cases: impl IntoIterator<Item = TimestampCase<Reading>>,
) -> crate::CheckedSample<Vec<TimestampWire<Reading>>> {
  let readings: Vec<_> = cases
    .into_iter()
    .map(|(adapter, (encode, decode), source, wire, expected)| {
      let invalid = Value::Bool(false);
      let encoded = encode(&source, Serializer);
      let decoded = decode(wire.clone());
      let rejected = decode(invalid.clone());
      (adapter, (source, wire, expected, invalid), (encoded, decoded, rejected))
    })
    .collect();
  strict_test_support::ensure_that(
    readings,
    "each adapter preserves its wire value, calendar precision, and type error",
    |rows| {
      rows
        .iter()
        .all(|&(_, (_, ref wire, ref expected, _), (ref encoded, ref decoded, ref rejected))| {
          encoded.as_ref().is_ok_and(|value| value == wire)
            && decoded.as_ref().is_ok_and(|value| value == expected)
            && rejected.as_ref().is_err_and(|error| error.classify() == Category::Data)
        })
    },
  )
  .map_err(Box::new)
}

/// A timestamp adapter paired with its precision in nanoseconds.
#[cfg(test)]
pub(crate) type FractionalTimestampCodec<Reading> = (&'static str, i64, JsonTimestampCodec<Reading>);

/// Test a reading just before the epoch at each wire precision.
#[cfg(test)]
pub(crate) fn check_negative_timestamp_fractions<Reading: PartialEq>(
  codecs: impl IntoIterator<Item = FractionalTimestampCodec<Reading>>,
  instant: impl Fn(i64) -> Reading,
) -> crate::CheckedSample<Vec<TimestampWire<Reading>>> {
  check_timestamp_wires(
    codecs
      .into_iter()
      .map(|(name, unit, codec)| (name, codec, instant(-1), Value::from(-1), instant(unit.saturating_neg()))),
  )
}

/// An optional timestamp adapter, identified by precision.
#[cfg(test)]
pub(crate) type OptionalTimestampCodec<Reading> = (&'static str, JsonTimestampCodec<Option<Reading>>);

/// Test that null and the numeric epoch remain distinct at each wire precision.
#[cfg(test)]
pub(crate) fn check_optional_timestamps<Reading: Copy + PartialEq>(
  codecs: impl IntoIterator<Item = OptionalTimestampCodec<Reading>>,
  epoch: Reading,
) -> crate::CheckedSample<Vec<TimestampWire<Option<Reading>>>> {
  check_timestamp_wires(codecs.into_iter().flat_map(|(name, codec)| {
    [(None, Value::Null), (Some(epoch), Value::from(0))]
      .into_iter()
      .map(move |(source, wire)| (name, codec, source, wire, source))
  }))
}

#[cfg(test)]
mod tests {
  use core::convert::Infallible;
  use core::fmt;

  use super::FractionalTimestampCodec;
  use super::OptionalTimestampCodec;
  use super::TimestampWire;
  use super::check_negative_timestamp_fractions;
  use super::check_optional_timestamps;
  use super::ts_microseconds;
  use super::ts_microseconds_option;
  use super::ts_milliseconds;
  use super::ts_milliseconds_option;
  use super::ts_nanoseconds;
  use super::ts_nanoseconds_option;
  use super::ts_seconds;
  use super::ts_seconds_option;
  use crate::BinaryReading;
  use crate::DateTime;
  use crate::FixedOffset;
  #[cfg(feature = "clock")]
  use crate::Local;
  use crate::MappedLocalTime;
  use crate::NaiveDateTime;
  use crate::Offset;
  use crate::TimeZone;
  use crate::Utc;
  use crate::check_binary;

  /// These spellings represent the same instant with different source offsets.
  const JSON_TIMES: [(&str, i32); 2] = [(r#""2014-07-24T12:34:06Z""#, 0), (r#""2014-07-24T13:57:06+01:23""#, 4_980)];

  /// UTC reference for the serialization fixtures.
  fn july_reading() -> Option<DateTime<Utc>> {
    Utc.with_ymd_and_hms(2014, 7, 24, 12, 34, 6).single()
  }

  /// Original instant, JSON encoder outcome, and required wire representation.
  type WireTime = (Option<(DateTime<FixedOffset>, serde_json::Result<String>)>, &'static str);

  #[test]
  fn test_serde_serialize() -> crate::PredicateTest<[WireTime; 3]> {
    let utc = july_reading().map(|instant| (instant.fixed_offset(), serde_json::to_string(&instant)));
    let fixed = |seconds| {
      let zone = FixedOffset::east_opt(seconds)?;
      let instant = zone.with_ymd_and_hms(2014, 7, 24, 12, 34, 6).single()?;
      Some((instant, serde_json::to_string(&instant)))
    };
    let cases = [
      (utc, JSON_TIMES[0].0),
      (fixed(3_660), r#""2014-07-24T12:34:06+01:01""#),
      // RFC 3339 has no offset seconds. A +01:00:50 displacement rounds to +01:01.
      (fixed(3_650), r#""2014-07-24T12:34:06+01:01""#),
    ];
    strict_test_support::ensure_that(
      cases,
      "UTC uses Z and fractional-minute offsets round to the nearest minute",
      |rows| {
        rows.iter().all(|&(ref reading, expected)| {
          reading
            .as_ref()
            .is_some_and(|sample| sample.1.as_ref().is_ok_and(|text| text == expected))
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Complete UTC and fixed-offset decodings of a JSON string and its expected displacement.
  type JsonReading = (
    &'static str,
    Option<i32>,
    serde_json::Result<DateTime<Utc>>,
    serde_json::Result<DateTime<FixedOffset>>,
  );

  /// Reference instant and the source input and decoded values for every spelling.
  type JsonReadings = (Option<DateTime<Utc>>, Vec<JsonReading>);

  #[test]
  fn test_serde_deserialize() -> crate::PredicateTest<JsonReadings> {
    let rows: Vec<JsonReading> = JSON_TIMES
      .into_iter()
      .map(|(text, offset)| (text, Some(offset)))
      .chain([(r#""2014-07-32T12:34:06Z""#, None)])
      .map(|(text, offset)| (text, offset, serde_json::from_str(text), serde_json::from_str(text)))
      .collect::<Vec<_>>();
    let matches_wire = |expected, &(_, offset, ref utc, ref fixed): &JsonReading| {
      let Some(seconds) = offset else {
        return utc.as_ref().is_err_and(serde_json::Error::is_data) && fixed.as_ref().is_err_and(serde_json::Error::is_data);
      };
      // DateTime equality compares UTC instants across timezones. Compare the offsets
      // separately to catch normalization or loss of the wire displacement.
      utc.as_ref().is_ok_and(|read| *read == expected && read.offset() == &Utc)
        && fixed
          .as_ref()
          .is_ok_and(|read| *read == expected && read.offset().local_minus_utc() == seconds)
    };
    strict_test_support::ensure_that(
      (july_reading(), rows),
      "UTC normalization, original fixed offset and invalid JSON date",
      |&(reference, ref readings)| {
        let Some(expected) = reference else { return false };
        readings.iter().all(|reading| matches_wire(expected, reading))
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// UTC reference and the complete result of each local deserialization.
  #[cfg(feature = "clock")]
  type LocalWireReadings = (Option<DateTime<Utc>>, [serde_json::Result<DateTime<Local>>; 2]);

  #[cfg(feature = "clock")]
  #[test]
  fn local_deserialization_preserves_the_instant() -> crate::PredicateTest<LocalWireReadings> {
    // The expected local offset depends on the host timezone. Both inputs still have the
    // same independent UTC reference.
    let readings = JSON_TIMES.map(|(text, _)| serde_json::from_str::<DateTime<Local>>(text));
    strict_test_support::ensure_that(
      (july_reading(), readings),
      "both wire offsets resolve to the same local instant",
      |&(reference, ref rows)| {
        reference.as_ref().is_some_and(|expected| {
          rows
            .iter()
            .all(|reading| reading.as_ref().is_ok_and(|instant| instant == expected))
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// The non-self-describing binary format preserves both UTC fields of the date-time.
  #[test]
  fn test_serde_bincode() -> crate::PredicateTest<BinaryReading<DateTime<Utc>>> {
    check_binary(july_reading(), |original, decoded| {
      original == decoded && original.offset() == decoded.offset()
    })
    .map(drop)
  }

  #[test]
  fn utc_timestamp_adapters_floor_negative_fractions() -> crate::PredicateTest<Vec<TimestampWire<DateTime<Utc>>>> {
    let codecs: [FractionalTimestampCodec<DateTime<Utc>>; 4] = [
      ("UTC seconds", 1_000_000_000, (ts_seconds::serialize, ts_seconds::deserialize)),
      (
        "UTC milliseconds",
        1_000_000,
        (ts_milliseconds::serialize, ts_milliseconds::deserialize),
      ),
      (
        "UTC microseconds",
        1_000,
        (ts_microseconds::serialize, ts_microseconds::deserialize),
      ),
      ("UTC nanoseconds", 1, (ts_nanoseconds::serialize, ts_nanoseconds::deserialize)),
    ];
    check_negative_timestamp_fractions(codecs, DateTime::from_timestamp_nanos).map(drop)
  }

  /// Observations from a timestamp adapter accepting an optional UTC instant.
  type OptionalUtcWire = TimestampWire<Option<DateTime<Utc>>>;

  #[test]
  fn optional_utc_timestamp_adapters_distinguish_zero_and_null() -> crate::PredicateTest<Vec<OptionalUtcWire>> {
    let codecs: [OptionalTimestampCodec<DateTime<Utc>>; 4] = [
      (
        "optional UTC seconds",
        (ts_seconds_option::serialize, ts_seconds_option::deserialize),
      ),
      (
        "optional UTC milliseconds",
        (ts_milliseconds_option::serialize, ts_milliseconds_option::deserialize),
      ),
      (
        "optional UTC microseconds",
        (ts_microseconds_option::serialize, ts_microseconds_option::deserialize),
      ),
      (
        "optional UTC nanoseconds",
        (ts_nanoseconds_option::serialize, ts_nanoseconds_option::deserialize),
      ),
    ];
    check_optional_timestamps(codecs, DateTime::UNIX_EPOCH).map(drop)
  }

  /// An offset whose debug representation differs from the required RFC 3339 wire spelling.
  #[derive(Clone, Copy)]
  struct NamedOffset(FixedOffset);

  impl fmt::Debug for NamedOffset {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
      formatter.write_str("TEST")
    }
  }

  impl TimeZone for NamedOffset {
    type Offset = Self;
    type OffsetError = Infallible;
    fn from_offset(offset: &Self) -> Self {
      *offset
    }
    fn offset_from_local_datetime(&self, _: NaiveDateTime) -> MappedLocalTime<Self> {
      MappedLocalTime::Single(*self)
    }
    fn offset_from_utc_datetime(&self, _: NaiveDateTime) -> Result<Self, Self::OffsetError> {
      Ok(*self)
    }
  }

  impl Offset for NamedOffset {
    fn fix(&self) -> FixedOffset {
      self.0
    }
  }

  /// Original named offset and its encoding and decoding outcomes.
  type NamedReading = Option<(DateTime<NamedOffset>, serde_json::Result<(String, DateTime<FixedOffset>)>)>;

  #[test]
  fn test_serde_no_offset_debug() -> Result<(), strict_test_support::PredicateFailure<NamedReading>> {
    let sample = FixedOffset::east_opt(54_000)
      .and_then(|offset| NamedOffset(offset).with_ymd_and_hms(2023, 4, 24, 21, 10, 33).single())
      .map(|original| {
        let result = serde_json::to_string(&original).and_then(|json| serde_json::from_str(&json).map(|decoded| (json, decoded)));
        (original, result)
      });
    strict_test_support::ensure_that(
      sample,
      "the wire format uses the numeric offset even when Debug prints a name",
      |reading: &NamedReading| {
        let Some((ref original, Ok((ref wire, ref decoded)))) = *reading else {
          return false;
        };
        format!("{:?}", original.offset()) == "TEST"
          && wire == r#""2023-04-24T21:10:33+15:00""#
          && decoded == original
          && *decoded.offset() == original.offset().fix()
      },
    )
    .map(drop)
  }
}
