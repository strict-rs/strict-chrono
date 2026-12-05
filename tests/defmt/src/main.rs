//! Emit real `defmt` frames for values whose display preserves borrowed content and signs.

use std::process::ExitCode;

use chrono::Days;
use chrono::Month;
use chrono::NaiveDate;
use chrono::NaiveDateTime;
use chrono::Utc;
use chrono::format::Fixed;
use chrono::format::Item;
use chrono::format::Numeric;
use chrono::format::Pad;
use defmt_stdout as _;

fn main() -> ExitCode {
  let (Some(before_era), Some(expanded_year), Err(invalid_month), Err(trailing_input)) = (
    NaiveDate::from_ymd_opt(-1, 1, 2),
    NaiveDate::from_ymd_opt(10_000, 3, 4),
    Month::try_from(13_u8),
    NaiveDate::parse_from_str("2024-02-29z", "%Y-%m-%d"),
  ) else {
    return ExitCode::FAILURE;
  };
  defmt::println!("literal={=?}", Item::Literal("clock").into_owned());
  defmt::println!("space={=?}", Item::Space("\t ").into_owned());
  defmt::println!(
    "directives={=?}, {=?}",
    Item::Numeric(Numeric::Year, Pad::Zero),
    Item::Fixed(Fixed::LongMonthName)
  );
  defmt::println!("BCE={=?}", before_era);
  defmt::println!("expanded={=?}", expanded_year);
  defmt::println!("epoch={=?}{=?}", NaiveDateTime::default(), Utc);
  defmt::println!("days={=?}", Days::new(u64::MAX));
  defmt::println!("errors={=?}, {=?}", invalid_month, trailing_input);
  ExitCode::SUCCESS
}
