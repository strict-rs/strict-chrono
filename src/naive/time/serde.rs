use super::NaiveTime;

// Binary serializers also use the clock string. The parser reconstructs a leap fraction from
// second 60. A fraction of a billion nanoseconds attached to an earlier second can display as
// an ordinary next second, so that representation does not preserve every leap fraction.
crate::serde::calendar_text_serde!(NaiveTime, "a formatted time string", |reading| reading);

#[cfg(test)]
mod tests {
  use serde_json::error::Category;

  use crate::BinaryReading;
  use crate::NaiveTime;
  use crate::check_binary;
  use crate::serde::CalendarDecodingFailure;
  use crate::serde::CalendarEncodingFailure;
  use crate::serde::check_calendar_decoding;
  use crate::serde::check_calendar_encoding;

  /// Calendar samples and their canonical JSON string encodings.
  fn canonical_readings() -> [(Option<NaiveTime>, &'static str); 8] {
    [
      (Some(NaiveTime::MIN), r#""00:00:00""#),
      (NaiveTime::from_hms_milli_opt(0, 0, 0, 950), r#""00:00:00.950""#),
      (NaiveTime::from_hms_milli_opt(0, 0, 59, 1000), r#""00:00:60""#),
      (NaiveTime::from_hms_opt(0, 1, 2), r#""00:01:02""#),
      (NaiveTime::from_hms_nano_opt(3, 5, 7, 98_765_432), r#""03:05:07.098765432""#),
      (NaiveTime::from_hms_opt(7, 8, 9), r#""07:08:09""#),
      (NaiveTime::from_hms_micro_opt(12, 34, 56, 789), r#""12:34:56.000789""#),
      (NaiveTime::from_hms_nano_opt(23, 59, 59, 1_999_999_999), r#""23:59:60.999999999""#),
    ]
  }

  #[test]
  fn test_serde_serialize() -> Result<(), CalendarEncodingFailure<NaiveTime>> {
    check_calendar_encoding(canonical_readings()).map(drop)
  }

  #[test]
  fn test_serde_deserialize() -> Result<(), CalendarDecodingFailure<NaiveTime>> {
    let accepted = canonical_readings()
      .map(|(expected, input)| (input, expected))
      .into_iter()
      .chain([
        (r#""0:0:0""#, Some(NaiveTime::MIN)),
        (r#""0:0:0.95""#, NaiveTime::from_hms_milli_opt(0, 0, 0, 950)),
        (
          r#""23:59:60.9999999999997""#,
          NaiveTime::from_hms_nano_opt(23, 59, 59, 1_999_999_999),
        ),
      ]);
    let rejected = [
      r#""""#, r#""000000""#, r#""00:00:61""#, r#""00:60:00""#, r#""24:00:00""#, r#""23:59:59,1""#, r#""012:34:56""#, r#""hh:mm:ss""#, "0",
      "86399", "{}",
    ]
    .map(|input| (input, Category::Data));
    check_calendar_decoding(accepted, rejected).map(drop)
  }

  #[test]
  fn test_serde_bincode() -> crate::PredicateTest<BinaryReading<NaiveTime>> {
    check_binary(NaiveTime::from_hms_nano_opt(3, 5, 7, 98_765_432), PartialEq::eq).map(drop)
  }
}
