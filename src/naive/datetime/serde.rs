use super::NaiveDateTime;

crate::serde::calendar_text_serde!(
  /// Serialize a `NaiveDateTime` as an ISO 8601 string.
  ///
  /// See [the `naive::serde` module](crate::naive::serde) for alternate serialization formats.
  NaiveDateTime,
  "a formatted date and time string",
  |reading| &reading.iso8601()
);

/// Used to serialize/deserialize from nanosecond-precision timestamps
///
/// # Example:
///
/// ```rust
/// # use chrono::{NaiveDate, NaiveDateTime};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::naive::serde::ts_nanoseconds;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_nanoseconds")]
///   time: NaiveDateTime,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
///   .and_then(|date| date.and_hms_nano_opt(2, 4, 59, 918_355_733));
/// let round_trip = time.map(|time| {
///   serde_json::to_string(&S {
///     time,
///   })
///   .map(|text| {
///     let decoded = serde_json::from_str::<S>(&text).map(|record| record.time);
///     (text, decoded)
///   })
/// });
/// strict_test_support::ensure_that(
///   round_trip,
///   "naive nanosecond timestamp round trip",
///   |reading| {
///     reading.as_ref().is_some_and(|result| {
///       result.as_ref().is_ok_and(|(text, decoded)| {
///         text == r#"{"time":1526522699918355733}"#
///           && decoded.as_ref().is_ok_and(|instant| Some(*instant) == time)
///       })
///     })
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_nanoseconds {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use crate::NaiveDateTime;
  use crate::serde::NaiveTimestamp;
  use crate::serde::NanoSecondsTimestampVisitor;
  use crate::serde::TimestampUnit;

  /// Serialize a datetime into an integer number of nanoseconds since the epoch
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
  /// # use chrono::{NaiveDate, NaiveDateTime};
  /// # use serde_derive::Serialize;
  /// use chrono::naive::serde::ts_nanoseconds::serialize as to_nano_ts;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_nano_ts")]
  ///   time: NaiveDateTime,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
  ///   .and_then(|date| date.and_hms_nano_opt(2, 4, 59, 918_355_733));
  /// let encoded = time.map(|time| {
  ///   serde_json::to_string(&S {
  ///     time,
  ///   })
  /// });
  /// strict_test_support::ensure_that(encoded, "encode the nanosecond count", |reading| {
  ///   reading.as_ref().is_some_and(|result| {
  ///     result.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355733}"#)
  ///   })
  /// })
  /// .map(drop)
  /// # }
  /// ```
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of naive timestamps as nanoseconds"
  )]
  pub fn serialize<Encoder>(datetime: &impl Borrow<NaiveDateTime>, serializer: Encoder) -> Result<Encoder::Ok, Encoder::Error>
  where
    Encoder: ser::Serializer,
  {
    TimestampUnit::Nanos.serialize(datetime.borrow().and_utc(), serializer)
  }

  /// Deserialize a `NaiveDateTime` from a nanoseconds timestamp
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, NaiveDateTime};
  /// # use serde_derive::Deserialize;
  /// use chrono::naive::serde::ts_nanoseconds::deserialize as from_nano_ts;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_nano_ts")]
  ///   time: NaiveDateTime,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings =
  ///   [r#"{"time":1526522699918355733}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected =
  ///   [1_526_522_699_918_355_733, -1].map(|nanos| DateTime::from_timestamp_nanos(nanos).naive_utc());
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
  ///
  /// # Errors
  ///
  /// Returns the deserializer's error for an invalid integer timestamp.
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<NaiveDateTime, Decoder::Error> {
    decoder.deserialize_i64(NaiveTimestamp(NanoSecondsTimestampVisitor))
  }
}

/// Ser/de to/from optional timestamps in nanoseconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// # use chrono::naive::{NaiveDate, NaiveDateTime};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::naive::serde::ts_nanoseconds_option;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_nanoseconds_option")]
///   time: Option<NaiveDateTime>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
///   .and_then(|date| date.and_hms_nano_opt(2, 4, 59, 918_355_733));
/// let round_trip = serde_json::to_string(&S {
///   time,
/// })
/// .map(|text| {
///   let decoded = serde_json::from_str::<S>(&text).map(|record| record.time);
///   (text, decoded)
/// });
/// strict_test_support::ensure_that(
///   round_trip,
///   "optional naive nanosecond timestamp round trip",
///   |reading| {
///     reading.as_ref().is_ok_and(|(text, decoded)| {
///       text == r#"{"time":1526522699918355733}"#
///         && decoded.as_ref().is_ok_and(|instant| *instant == time)
///     })
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_nanoseconds_option {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use crate::NaiveDateTime;
  use crate::serde::NaiveTimestamp;
  use crate::serde::NanoSecondsTimestampVisitor;
  use crate::serde::TimestampUnit;

  /// Serialize a datetime into an integer number of nanoseconds since the epoch or none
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
  /// # use chrono::naive::{NaiveDate, NaiveDateTime};
  /// # use serde_derive::Serialize;
  /// use chrono::naive::serde::ts_nanoseconds_option::serialize as to_nano_tsopt;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_nano_tsopt")]
  ///   time: Option<NaiveDateTime>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time = NaiveDate::from_ymd_opt(2018, 5, 17)
  ///   .and_then(|date| date.and_hms_nano_opt(2, 4, 59, 918_355_733));
  /// let encoded = serde_json::to_string(&S {
  ///   time,
  /// });
  /// strict_test_support::ensure_that(
  ///   encoded,
  ///   "a present nanosecond timestamp encodes as an integer",
  ///   |wire| wire.as_deref().is_ok_and(|text| text == r#"{"time":1526522699918355733}"#),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of optional naive timestamps as nanoseconds"
  )]
  pub fn serialize<Encoder>(datetime: &impl Borrow<Option<NaiveDateTime>>, serializer: Encoder) -> Result<Encoder::Ok, Encoder::Error>
  where
    Encoder: ser::Serializer,
  {
    TimestampUnit::Nanos.serialize_optional(datetime.borrow().map(NaiveDateTime::and_utc), serializer)
  }

  /// Deserialize a `NaiveDateTime` from a nanosecond timestamp or none
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, NaiveDateTime};
  /// # use serde_derive::Deserialize;
  /// use chrono::naive::serde::ts_nanoseconds_option::deserialize as from_nano_tsopt;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_nano_tsopt")]
  ///   time: Option<NaiveDateTime>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings =
  ///   [r#"{"time":1526522699918355733}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected =
  ///   [1_526_522_699_918_355_733, -1].map(|nanos| DateTime::from_timestamp_nanos(nanos).naive_utc());
  /// strict_test_support::ensure_that(readings, "read optional signed nanoseconds", |results| {
  ///   results
  ///     .iter()
  ///     .zip(expected)
  ///     .all(|(result, instant)| result.as_ref().is_ok_and(|record| record.time == Some(instant)))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the deserializer's error for an invalid integer timestamp. An absent value decodes to
  /// `None`.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde decoding of optional naive timestamps encoded as nanoseconds"
  )]
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<Option<NaiveDateTime>, Decoder::Error> {
    TimestampUnit::Nanos.optional(decoder, NaiveTimestamp(NanoSecondsTimestampVisitor))
  }
}

/// Used to serialize/deserialize from microsecond-precision timestamps
///
/// # Example:
///
/// ```rust
/// # use chrono::{NaiveDate, NaiveDateTime};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::naive::serde::ts_microseconds;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_microseconds")]
///   time: NaiveDateTime,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time =
///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_micro_opt(2, 4, 59, 918_355));
/// let round_trip = time.map(|time| {
///   serde_json::to_string(&S {
///     time,
///   })
///   .map(|text| {
///     let decoded = serde_json::from_str::<S>(&text).map(|record| record.time);
///     (text, decoded)
///   })
/// });
/// strict_test_support::ensure_that(
///   round_trip,
///   "naive microsecond timestamp round trip",
///   |reading| {
///     reading.as_ref().is_some_and(|result| {
///       result.as_ref().is_ok_and(|(text, decoded)| {
///         text == r#"{"time":1526522699918355}"#
///           && decoded.as_ref().is_ok_and(|instant| Some(*instant) == time)
///       })
///     })
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_microseconds {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use crate::NaiveDateTime;
  use crate::serde::MicroSecondsTimestampVisitor;
  use crate::serde::NaiveTimestamp;
  use crate::serde::TimestampUnit;

  /// Serialize a datetime into an integer number of microseconds since the epoch
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{NaiveDate, NaiveDateTime};
  /// # use serde_derive::Serialize;
  /// use chrono::naive::serde::ts_microseconds::serialize as to_micro_ts;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_micro_ts")]
  ///   time: NaiveDateTime,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time =
  ///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_micro_opt(2, 4, 59, 918_355));
  /// let encoded = time.map(|time| {
  ///   serde_json::to_string(&S {
  ///     time,
  ///   })
  /// });
  /// strict_test_support::ensure_that(encoded, "encode the microsecond count", |reading| {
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
  /// Returns the serializer's error if it cannot encode the microseconds timestamp.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of naive timestamps as microseconds"
  )]
  pub fn serialize<Encoder>(datetime: &impl Borrow<NaiveDateTime>, serializer: Encoder) -> Result<Encoder::Ok, Encoder::Error>
  where
    Encoder: ser::Serializer,
  {
    TimestampUnit::Micros.serialize(datetime.borrow().and_utc(), serializer)
  }

  /// Deserialize a `NaiveDateTime` from a microseconds timestamp
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, NaiveDateTime};
  /// # use serde_derive::Deserialize;
  /// use chrono::naive::serde::ts_microseconds::deserialize as from_micro_ts;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_micro_ts")]
  ///   time: NaiveDateTime,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings = [r#"{"time":1526522699918355}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected = [1_526_522_699_918_355_000, -1_000]
  ///   .map(|nanos| DateTime::from_timestamp_nanos(nanos).naive_utc());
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
  /// Returns the deserializer's error for an invalid integer timestamp or a value outside the
  /// calendar range.
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<NaiveDateTime, Decoder::Error> {
    decoder.deserialize_i64(NaiveTimestamp(MicroSecondsTimestampVisitor))
  }
}

/// Ser/de to/from optional timestamps in microseconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// # use chrono::naive::{NaiveDate, NaiveDateTime};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::naive::serde::ts_microseconds_option;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_microseconds_option")]
///   time: Option<NaiveDateTime>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time =
///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_micro_opt(2, 4, 59, 918_355));
/// let round_trip = serde_json::to_string(&S {
///   time,
/// })
/// .map(|text| {
///   let decoded = serde_json::from_str::<S>(&text).map(|record| record.time);
///   (text, decoded)
/// });
/// strict_test_support::ensure_that(
///   round_trip,
///   "optional naive microsecond timestamp round trip",
///   |reading| {
///     reading.as_ref().is_ok_and(|(text, decoded)| {
///       text == r#"{"time":1526522699918355}"#
///         && decoded.as_ref().is_ok_and(|instant| *instant == time)
///     })
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_microseconds_option {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use crate::NaiveDateTime;
  use crate::serde::MicroSecondsTimestampVisitor;
  use crate::serde::NaiveTimestamp;
  use crate::serde::TimestampUnit;

  /// Serialize a datetime into an integer number of microseconds since the epoch or none
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::naive::{NaiveDate, NaiveDateTime};
  /// # use serde_derive::Serialize;
  /// use chrono::naive::serde::ts_microseconds_option::serialize as to_micro_tsopt;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_micro_tsopt")]
  ///   time: Option<NaiveDateTime>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time =
  ///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_micro_opt(2, 4, 59, 918_355));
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
  /// Returns the serializer's error if it cannot encode the optional microseconds timestamp.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of optional naive timestamps as microseconds"
  )]
  pub fn serialize<Encoder>(datetime: &impl Borrow<Option<NaiveDateTime>>, serializer: Encoder) -> Result<Encoder::Ok, Encoder::Error>
  where
    Encoder: ser::Serializer,
  {
    TimestampUnit::Micros.serialize_optional(datetime.borrow().map(NaiveDateTime::and_utc), serializer)
  }

  /// Deserialize a `NaiveDateTime` from a microsecond timestamp or none
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, NaiveDateTime};
  /// # use serde_derive::Deserialize;
  /// use chrono::naive::serde::ts_microseconds_option::deserialize as from_micro_tsopt;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_micro_tsopt")]
  ///   time: Option<NaiveDateTime>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings = [r#"{"time":1526522699918355}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected = [1_526_522_699_918_355_000, -1_000]
  ///   .map(|nanos| DateTime::from_timestamp_nanos(nanos).naive_utc());
  /// strict_test_support::ensure_that(readings, "read optional signed microseconds", |results| {
  ///   results
  ///     .iter()
  ///     .zip(expected)
  ///     .all(|(result, instant)| result.as_ref().is_ok_and(|record| record.time == Some(instant)))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the deserializer's error for an invalid integer timestamp or a value outside the
  /// calendar range. An absent value decodes to `None`.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde decoding of optional naive timestamps encoded as microseconds"
  )]
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<Option<NaiveDateTime>, Decoder::Error> {
    TimestampUnit::Micros.optional(decoder, NaiveTimestamp(MicroSecondsTimestampVisitor))
  }
}

/// Used to serialize/deserialize from millisecond-precision timestamps
///
/// # Example:
///
/// ```rust
/// # use chrono::{NaiveDate, NaiveDateTime};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::naive::serde::ts_milliseconds;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_milliseconds")]
///   time: NaiveDateTime,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time =
///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_milli_opt(2, 4, 59, 918));
/// let round_trip = time.map(|time| {
///   serde_json::to_string(&S {
///     time,
///   })
///   .map(|text| {
///     let decoded = serde_json::from_str::<S>(&text).map(|record| record.time);
///     (text, decoded)
///   })
/// });
/// strict_test_support::ensure_that(
///   round_trip,
///   "naive millisecond timestamp round trip",
///   |reading| {
///     reading.as_ref().is_some_and(|result| {
///       result.as_ref().is_ok_and(|(text, decoded)| {
///         text == r#"{"time":1526522699918}"#
///           && decoded.as_ref().is_ok_and(|instant| Some(*instant) == time)
///       })
///     })
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_milliseconds {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use crate::NaiveDateTime;
  use crate::serde::MilliSecondsTimestampVisitor;
  use crate::serde::NaiveTimestamp;
  use crate::serde::TimestampUnit;

  /// Serialize a datetime into an integer number of milliseconds since the epoch
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{NaiveDate, NaiveDateTime};
  /// # use serde_derive::Serialize;
  /// use chrono::naive::serde::ts_milliseconds::serialize as to_milli_ts;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_milli_ts")]
  ///   time: NaiveDateTime,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time =
  ///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_milli_opt(2, 4, 59, 918));
  /// let encoded = time.map(|time| {
  ///   serde_json::to_string(&S {
  ///     time,
  ///   })
  /// });
  /// strict_test_support::ensure_that(encoded, "encode the millisecond count", |reading| {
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
  /// Returns the serializer's error if it cannot encode the milliseconds timestamp.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of naive timestamps as milliseconds"
  )]
  pub fn serialize<Encoder>(datetime: &impl Borrow<NaiveDateTime>, serializer: Encoder) -> Result<Encoder::Ok, Encoder::Error>
  where
    Encoder: ser::Serializer,
  {
    TimestampUnit::Millis.serialize(datetime.borrow().and_utc(), serializer)
  }

  /// Deserialize a `NaiveDateTime` from a milliseconds timestamp
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, NaiveDateTime};
  /// # use serde_derive::Deserialize;
  /// use chrono::naive::serde::ts_milliseconds::deserialize as from_milli_ts;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_milli_ts")]
  ///   time: NaiveDateTime,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings = [r#"{"time":1526522699918}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected = [1_526_522_699_918_000_000, -1_000_000]
  ///   .map(|nanos| DateTime::from_timestamp_nanos(nanos).naive_utc());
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
  /// Returns the deserializer's error for an invalid integer timestamp or a value outside the
  /// calendar range.
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<NaiveDateTime, Decoder::Error> {
    decoder.deserialize_i64(NaiveTimestamp(MilliSecondsTimestampVisitor))
  }
}

/// Ser/de to/from optional timestamps in milliseconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// # use chrono::naive::{NaiveDate, NaiveDateTime};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::naive::serde::ts_milliseconds_option;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_milliseconds_option")]
///   time: Option<NaiveDateTime>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time =
///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_milli_opt(2, 4, 59, 918));
/// let round_trip = serde_json::to_string(&S {
///   time,
/// })
/// .map(|text| {
///   let decoded = serde_json::from_str::<S>(&text).map(|record| record.time);
///   (text, decoded)
/// });
/// strict_test_support::ensure_that(
///   round_trip,
///   "optional naive millisecond timestamp round trip",
///   |reading| {
///     reading.as_ref().is_ok_and(|(text, decoded)| {
///       text == r#"{"time":1526522699918}"#
///         && decoded.as_ref().is_ok_and(|instant| *instant == time)
///     })
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_milliseconds_option {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use crate::NaiveDateTime;
  use crate::serde::MilliSecondsTimestampVisitor;
  use crate::serde::NaiveTimestamp;
  use crate::serde::TimestampUnit;

  /// Serialize a datetime into an integer number of milliseconds since the epoch or none
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::naive::{NaiveDate, NaiveDateTime};
  /// # use serde_derive::Serialize;
  /// use chrono::naive::serde::ts_milliseconds_option::serialize as to_milli_tsopt;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_milli_tsopt")]
  ///   time: Option<NaiveDateTime>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time =
  ///   NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_milli_opt(2, 4, 59, 918));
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
  /// Returns the serializer's error if it cannot encode the optional milliseconds timestamp.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of optional naive timestamps as milliseconds"
  )]
  pub fn serialize<Encoder>(datetime: &impl Borrow<Option<NaiveDateTime>>, serializer: Encoder) -> Result<Encoder::Ok, Encoder::Error>
  where
    Encoder: ser::Serializer,
  {
    TimestampUnit::Millis.serialize_optional(datetime.borrow().map(NaiveDateTime::and_utc), serializer)
  }

  /// Deserialize a `NaiveDateTime` from a millisecond timestamp or none
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, NaiveDateTime};
  /// # use serde_derive::Deserialize;
  /// use chrono::naive::serde::ts_milliseconds_option::deserialize as from_milli_tsopt;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_milli_tsopt")]
  ///   time: Option<NaiveDateTime>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let readings = [r#"{"time":1526522699918}"#, r#"{"time":-1}"#].map(serde_json::from_str::<S>);
  /// let expected = [1_526_522_699_918_000_000, -1_000_000]
  ///   .map(|nanos| DateTime::from_timestamp_nanos(nanos).naive_utc());
  /// strict_test_support::ensure_that(readings, "read optional signed milliseconds", |results| {
  ///   results
  ///     .iter()
  ///     .zip(expected)
  ///     .all(|(result, instant)| result.as_ref().is_ok_and(|record| record.time == Some(instant)))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the deserializer's error for an invalid integer timestamp or a value outside the
  /// calendar range. An absent value decodes to `None`.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde decoding of optional naive timestamps encoded as milliseconds"
  )]
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<Option<NaiveDateTime>, Decoder::Error> {
    TimestampUnit::Millis.optional(decoder, NaiveTimestamp(MilliSecondsTimestampVisitor))
  }
}

/// Used to serialize/deserialize from second-precision timestamps
///
/// # Example:
///
/// ```rust
/// # use chrono::{NaiveDate, NaiveDateTime};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::naive::serde::ts_seconds;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_seconds")]
///   time: NaiveDateTime,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2015, 5, 15).and_then(|date| date.and_hms_opt(10, 0, 0));
/// let round_trip = time.map(|time| {
///   serde_json::to_string(&S {
///     time,
///   })
///   .map(|text| {
///     let decoded = serde_json::from_str::<S>(&text).map(|record| record.time);
///     (text, decoded)
///   })
/// });
/// strict_test_support::ensure_that(round_trip, "naive second timestamp round trip", |reading| {
///   reading.as_ref().is_some_and(|result| {
///     result.as_ref().is_ok_and(|(text, decoded)| {
///       text == r#"{"time":1431684000}"#
///         && decoded.as_ref().is_ok_and(|instant| Some(*instant) == time)
///     })
///   })
/// })
/// .map(drop)
/// # }
/// ```
pub mod ts_seconds {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use crate::NaiveDateTime;
  use crate::serde::NaiveTimestamp;
  use crate::serde::SecondsTimestampVisitor;
  use crate::serde::TimestampUnit;

  /// Serialize a datetime into an integer number of seconds since the epoch
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{NaiveDate, NaiveDateTime};
  /// # use serde_derive::Serialize;
  /// use chrono::naive::serde::ts_seconds::serialize as to_ts;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_ts")]
  ///   time: NaiveDateTime,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time = NaiveDate::from_ymd_opt(2015, 5, 15).and_then(|date| date.and_hms_opt(10, 0, 0));
  /// let encoded = time.map(|time| {
  ///   serde_json::to_string(&S {
  ///     time,
  ///   })
  /// });
  /// strict_test_support::ensure_that(encoded, "encode the whole-second count", |reading| {
  ///   reading
  ///     .as_ref()
  ///     .is_some_and(|result| result.as_deref().is_ok_and(|text| text == r#"{"time":1431684000}"#))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the serializer's error if it cannot encode the seconds timestamp.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of naive timestamps as seconds"
  )]
  pub fn serialize<Encoder>(datetime: &impl Borrow<NaiveDateTime>, serializer: Encoder) -> Result<Encoder::Ok, Encoder::Error>
  where
    Encoder: ser::Serializer,
  {
    TimestampUnit::Seconds.serialize(datetime.borrow().and_utc(), serializer)
  }

  /// Deserialize a `NaiveDateTime` from a seconds timestamp
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, NaiveDateTime};
  /// # use serde_derive::Deserialize;
  /// use chrono::naive::serde::ts_seconds::deserialize as from_ts;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_ts")]
  ///   time: NaiveDateTime,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let parsed = serde_json::from_str::<S>(r#"{"time":1431684000}"#);
  /// let expected = DateTime::from_timestamp_nanos(1_431_684_000_000_000_000).naive_utc();
  /// strict_test_support::ensure_that(parsed, "read whole seconds as a naive datetime", |result| {
  ///   result.as_ref().is_ok_and(|record| record.time == expected)
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the deserializer's error for an invalid integer timestamp or a value outside the
  /// calendar range.
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<NaiveDateTime, Decoder::Error> {
    decoder.deserialize_i64(NaiveTimestamp(SecondsTimestampVisitor))
  }
}

/// Ser/de to/from optional timestamps in seconds
///
/// Intended for use with `serde`'s `with` attribute.
///
/// # Example:
///
/// ```rust
/// # use chrono::naive::{NaiveDate, NaiveDateTime};
/// # use serde_derive::{Deserialize, Serialize};
/// use chrono::naive::serde::ts_seconds_option;
/// #[derive(Deserialize, Serialize)]
/// struct S {
///   #[serde(with = "ts_seconds_option")]
///   time: Option<NaiveDateTime>,
/// }
///
/// # fn main() -> impl std::process::Termination {
/// let time = NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_opt(2, 4, 59));
/// let round_trip = serde_json::to_string(&S {
///   time,
/// })
/// .map(|text| {
///   let decoded = serde_json::from_str::<S>(&text).map(|record| record.time);
///   (text, decoded)
/// });
/// strict_test_support::ensure_that(
///   round_trip,
///   "optional naive second timestamp round trip",
///   |reading| {
///     reading.as_ref().is_ok_and(|(text, decoded)| {
///       text == r#"{"time":1526522699}"# && decoded.as_ref().is_ok_and(|instant| *instant == time)
///     })
///   },
/// )
/// .map(drop)
/// # }
/// ```
pub mod ts_seconds_option {
  use core::borrow::Borrow;

  use serde::de;
  use serde::ser;

  use crate::NaiveDateTime;
  use crate::serde::NaiveTimestamp;
  use crate::serde::SecondsTimestampVisitor;
  use crate::serde::TimestampUnit;

  /// Serialize a datetime into an integer number of seconds since the epoch or none
  ///
  /// Intended for use with `serde`s `serialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::naive::{NaiveDate, NaiveDateTime};
  /// # use serde_derive::Serialize;
  /// use chrono::naive::serde::ts_seconds_option::serialize as to_tsopt;
  /// #[derive(Serialize)]
  /// struct S {
  ///   #[serde(serialize_with = "to_tsopt")]
  ///   time: Option<NaiveDateTime>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let time = NaiveDate::from_ymd_opt(2018, 5, 17).and_then(|date| date.and_hms_opt(2, 4, 59));
  /// let encoded = serde_json::to_string(&S {
  ///   time,
  /// });
  /// strict_test_support::ensure_that(
  ///   encoded,
  ///   "a present second timestamp encodes as an integer",
  ///   |wire| wire.as_deref().is_ok_and(|text| text == r#"{"time":1526522699}"#),
  /// )
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the serializer's error if it cannot encode the optional seconds timestamp.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde encoding of optional naive timestamps as seconds"
  )]
  pub fn serialize<Encoder>(datetime: &impl Borrow<Option<NaiveDateTime>>, serializer: Encoder) -> Result<Encoder::Ok, Encoder::Error>
  where
    Encoder: ser::Serializer,
  {
    TimestampUnit::Seconds.serialize_optional(datetime.borrow().map(NaiveDateTime::and_utc), serializer)
  }

  /// Deserialize a `NaiveDateTime` from a second timestamp or none
  ///
  /// Intended for use with `serde`s `deserialize_with` attribute.
  ///
  /// # Example:
  ///
  /// ```rust
  /// # use chrono::{DateTime, NaiveDateTime};
  /// # use serde_derive::Deserialize;
  /// use chrono::naive::serde::ts_seconds_option::deserialize as from_tsopt;
  /// #[derive(Debug, PartialEq, Deserialize)]
  /// struct S {
  ///   #[serde(deserialize_with = "from_tsopt")]
  ///   time: Option<NaiveDateTime>,
  /// }
  ///
  /// # fn main() -> impl std::process::Termination {
  /// let parsed = serde_json::from_str::<S>(r#"{"time":1431684000}"#);
  /// let expected = DateTime::from_timestamp_nanos(1_431_684_000_000_000_000).naive_utc();
  /// strict_test_support::ensure_that(parsed, "read a present second timestamp", |result| {
  ///   result.as_ref().is_ok_and(|record| record.time == Some(expected))
  /// })
  /// .map(drop)
  /// # }
  /// ```
  ///
  /// # Errors
  ///
  /// Returns the deserializer's error for an invalid integer timestamp or a value outside the
  /// calendar range. An absent value decodes to `None`.
  #[allow(
    clippy::single_call_fn,
    reason = "supports downstream Serde decoding of optional naive timestamps encoded as seconds"
  )]
  pub fn deserialize<'de, Decoder: de::Deserializer<'de>>(decoder: Decoder) -> Result<Option<NaiveDateTime>, Decoder::Error> {
    TimestampUnit::Seconds.optional(decoder, NaiveTimestamp(SecondsTimestampVisitor))
  }
}

#[cfg(test)]
mod tests {
  use serde_derive::Deserialize;
  use serde_derive::Serialize;
  use serde_json::error::Category;

  use super::ts_microseconds;
  use super::ts_microseconds_option;
  use super::ts_milliseconds;
  use super::ts_milliseconds_option;
  use super::ts_nanoseconds;
  use super::ts_seconds;
  use super::ts_seconds_option;
  use crate::BinaryReading;
  use crate::DateTime;
  use crate::NaiveDate;
  use crate::NaiveDateTime;
  use crate::Utc;
  use crate::check_binary;
  use crate::serde::CalendarDecodingFailure;
  use crate::serde::CalendarEncodingFailure;
  use crate::serde::FractionalTimestampCodec;
  use crate::serde::OptionalTimestampCodec;
  use crate::serde::TimestampWire;
  use crate::serde::check_calendar_decoding;
  use crate::serde::check_calendar_encoding;
  use crate::serde::check_negative_timestamp_fractions;
  use crate::serde::check_optional_timestamps;
  use crate::serde::ts_nanoseconds_option;

  /// Calendar samples and their canonical JSON string encodings.
  fn canonical_readings() -> [(Option<NaiveDateTime>, &'static str); 6] {
    [
      (
        NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|day| day.and_hms_milli_opt(9, 10, 48, 90)),
        r#""2016-07-08T09:10:48.090""#,
      ),
      (
        NaiveDate::from_ymd_opt(2014, 7, 24).and_then(|day| day.and_hms_opt(12, 34, 6)),
        r#""2014-07-24T12:34:06""#,
      ),
      (
        NaiveDate::from_ymd_opt(0, 1, 1).and_then(|day| day.and_hms_milli_opt(0, 0, 59, 1000)),
        r#""0000-01-01T00:00:60""#,
      ),
      (
        NaiveDate::from_ymd_opt(-1, 12, 31).and_then(|day| day.and_hms_nano_opt(23, 59, 59, 7)),
        r#""-0001-12-31T23:59:59.000000007""#,
      ),
      (Some(NaiveDateTime::MIN), r#""-262143-01-01T00:00:00""#),
      (
        NaiveDate::MAX.and_hms_nano_opt(23, 59, 59, 1_999_999_999),
        r#""+262142-12-31T23:59:60.999999999""#,
      ),
    ]
  }

  #[test]
  fn test_serde_serialize() -> Result<(), CalendarEncodingFailure<NaiveDateTime>> {
    check_calendar_encoding(canonical_readings()).map(drop)
  }

  #[test]
  fn test_serde_deserialize() -> Result<(), CalendarDecodingFailure<NaiveDateTime>> {
    let accepted = canonical_readings()
      .map(|(expected, input)| (input, expected))
      .into_iter()
      .chain([
        (
          r#""2016-7-8T9:10:48.09""#,
          NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|day| day.and_hms_milli_opt(9, 10, 48, 90)),
        ),
        (
          r#""0-1-1T0:0:60""#,
          NaiveDate::from_ymd_opt(0, 1, 1).and_then(|day| day.and_hms_milli_opt(0, 0, 59, 1000)),
        ),
        (
          r#""+262142-12-31T23:59:60.9999999999997""#,
          NaiveDate::MAX.and_hms_nano_opt(23, 59, 59, 1_999_999_999),
        ),
      ]);
    let rejected = [
      r#""""#,
      r#""2016-07-08""#,
      r#""09:10:48.090""#,
      r#""20160708T091048.090""#,
      r#""2000-00-00T00:00:00""#,
      r#""2000-02-30T00:00:00""#,
      r#""2001-02-29T00:00:00""#,
      r#""2002-02-28T24:00:00""#,
      r#""2002-02-28T23:60:00""#,
      r#""2002-02-28T23:59:61""#,
      r#""2016-07-08T09:10:48,090""#,
      r#""2016-07-08 09:10:48.090""#,
      r#""2016-007-08T09:10:48.090""#,
      r#""yyyy-mm-ddThh:mm:ss.fffffffff""#,
      "20160708000000",
      "{}",
      r#"{"date":{"ymdf":20},"time":{"secs":0,"frac":0}}"#,
      "null",
    ]
    .map(|input| (input, Category::Data));
    check_calendar_decoding(accepted, rejected).map(drop)
  }

  // Bincode is relevant to test separately from JSON because
  // it is not self-describing.
  #[test]
  fn test_serde_bincode() -> crate::PredicateTest<BinaryReading<NaiveDateTime>> {
    let sample = NaiveDate::from_ymd_opt(2016, 7, 8).and_then(|day| day.and_hms_milli_opt(9, 10, 48, 90));
    check_binary(sample, PartialEq::eq).map(drop)
  }

  #[test]
  fn naive_timestamp_adapters_floor_negative_fractions() -> crate::PredicateTest<Vec<TimestampWire<NaiveDateTime>>> {
    let codecs: [FractionalTimestampCodec<NaiveDateTime>; 4] = [
      ("naive seconds", 1_000_000_000, (ts_seconds::serialize, ts_seconds::deserialize)),
      (
        "naive milliseconds",
        1_000_000,
        (ts_milliseconds::serialize, ts_milliseconds::deserialize),
      ),
      (
        "naive microseconds",
        1_000,
        (ts_microseconds::serialize, ts_microseconds::deserialize),
      ),
      ("naive nanoseconds", 1, (ts_nanoseconds::serialize, ts_nanoseconds::deserialize)),
    ];
    check_negative_timestamp_fractions(codecs, |nanos| DateTime::from_timestamp_nanos(nanos).naive_utc()).map(drop)
  }

  #[test]
  fn optional_naive_timestamp_adapters_distinguish_zero_and_null() -> crate::PredicateTest<Vec<TimestampWire<Option<NaiveDateTime>>>> {
    use super::ts_nanoseconds_option as naive_nanoseconds_option;
    let codecs: [OptionalTimestampCodec<NaiveDateTime>; 4] = [
      (
        "optional naive seconds",
        (ts_seconds_option::serialize, ts_seconds_option::deserialize),
      ),
      (
        "optional naive milliseconds",
        (ts_milliseconds_option::serialize, ts_milliseconds_option::deserialize),
      ),
      (
        "optional naive microseconds",
        (ts_microseconds_option::serialize, ts_microseconds_option::deserialize),
      ),
      (
        "optional naive nanoseconds",
        (naive_nanoseconds_option::serialize, naive_nanoseconds_option::deserialize),
      ),
    ];
    check_optional_timestamps(codecs, DateTime::UNIX_EPOCH.naive_utc()).map(drop)
  }

  /// Consecutive optional fields in a binary stream, with a nanosecond timestamp adapter.
  #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
  struct OptionalFields {
    /// A field preceding the timestamp in the binary record.
    sequence:  Option<i64>,
    /// Signed nanoseconds since the Unix epoch, or an absent timestamp.
    #[serde(with = "ts_nanoseconds_option")]
    timestamp: Option<DateTime<Utc>>,
  }

  #[test]
  fn test_serde_bincode_optional() -> crate::PredicateTest<BinaryReading<OptionalFields>> {
    [(Some(1), Some(61_000_000_000)), (Some(1), None), (None, Some(-1)), (None, None)]
      .into_iter()
      .map(|(sequence, nanos)| {
        check_binary(
          Some(OptionalFields {
            sequence,
            timestamp: nanos.map(DateTime::from_timestamp_nanos),
          }),
          PartialEq::eq,
        )
      })
      .collect::<Result<Vec<_>, _>>()
      .map(drop)
  }
}
