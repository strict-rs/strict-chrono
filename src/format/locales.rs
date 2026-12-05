//! Calendar names, designators, and format patterns selected by locale.

#[cfg(feature = "unstable-locales")]
pub use pure_rust_locales::Locale;

/// English formatting data when locale selection is disabled.
#[cfg(all(feature = "alloc", not(feature = "unstable-locales")))]
#[derive(Clone, Copy, Debug)]
pub(super) struct Locale;

#[cfg(all(feature = "alloc", feature = "unstable-locales"))]
/// Text supplied by the selected locale.
mod names {
  use pure_rust_locales::Locale;
  use pure_rust_locales::locale_match;

  /// POSIX formatting is the default for locale-independent APIs.
  pub(in crate::format) const fn default_locale() -> Locale {
    Locale::POSIX
  }
  /// Abbreviated month names in calendar order.
  pub(in crate::format) const fn short_months(locale: Locale) -> &'static [&'static str] {
    locale_match!(locale => LC_TIME::ABMON)
  }
  /// Full month names in calendar order.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps the localized full month table behind the same interface as English-only formatting"
  )]
  pub(in crate::format) const fn long_months(locale: Locale) -> &'static [&'static str] {
    locale_match!(locale => LC_TIME::MON)
  }
  /// Abbreviated weekday names starting with Sunday.
  pub(in crate::format) const fn short_weekdays(locale: Locale) -> &'static [&'static str] {
    locale_match!(locale => LC_TIME::ABDAY)
  }
  /// Full weekday names starting with Sunday.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps POSIX Sunday-first weekday selection inside the locale data adapter"
  )]
  pub(in crate::format) const fn long_weekdays(locale: Locale) -> &'static [&'static str] {
    locale_match!(locale => LC_TIME::DAY)
  }
  /// Morning and afternoon designators.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps locale-specific meridiem data separate from the formatter's case conversion"
  )]
  pub(in crate::format) const fn am_pm(locale: Locale) -> &'static [&'static str] {
    locale_match!(locale => LC_TIME::AM_PM)
  }
  /// Separator preceding a fractional second.
  pub(in crate::format) const fn decimal_point(locale: Locale) -> &'static str {
    locale_match!(locale => LC_NUMERIC::DECIMAL_POINT)
  }
}

#[cfg(all(feature = "alloc", not(feature = "unstable-locales")))]
/// English text for builds without selectable locales.
mod names {
  use super::Locale;
  use crate::Month;
  use crate::Weekday;

  /// The only available formatting locale in this configuration.
  pub(in crate::format) const fn default_locale() -> Locale {
    Locale
  }
  /// Abbreviated English month names in calendar order.
  pub(in crate::format) const fn short_months(_locale: Locale) -> &'static [&'static str] {
    &[
      "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
  }
  /// Full English month names in calendar order.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps the full English month table tied to Month names and ordered for the formatter's month indices"
  )]
  pub(in crate::format) const fn long_months(_locale: Locale) -> &'static [&'static str] {
    /// Names shared with the public month enumeration.
    const ENGLISH_MONTHS: [&str; 12] = [
      Month::January.name(),
      Month::February.name(),
      Month::March.name(),
      Month::April.name(),
      Month::May.name(),
      Month::June.name(),
      Month::July.name(),
      Month::August.name(),
      Month::September.name(),
      Month::October.name(),
      Month::November.name(),
      Month::December.name(),
    ];
    &ENGLISH_MONTHS
  }
  /// Abbreviated English weekday names in Sunday-first order.
  pub(in crate::format) const fn short_weekdays(_locale: Locale) -> &'static [&'static str] {
    &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
  }
  /// Full English weekday names in Sunday-first order.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps the English weekday names in the same Sunday-first order as the selectable locale tables"
  )]
  pub(in crate::format) const fn long_weekdays(_locale: Locale) -> &'static [&'static str] {
    /// Full names in the Sunday-first order of POSIX locale tables.
    const ENGLISH_WEEKDAYS: [&str; 7] = [
      Weekday::Sun.name(),
      Weekday::Mon.name(),
      Weekday::Tue.name(),
      Weekday::Wed.name(),
      Weekday::Thu.name(),
      Weekday::Fri.name(),
      Weekday::Sat.name(),
    ];
    &ENGLISH_WEEKDAYS
  }
  /// English twelve-hour clock designators.
  #[allow(
    clippy::single_call_fn,
    reason = "provides the English-only meridiem lookup through the same interface as localized formatting"
  )]
  pub(in crate::format) const fn am_pm(_locale: Locale) -> &'static [&'static str] {
    &["AM", "PM"]
  }
  /// English fractional-second separator.
  pub(in crate::format) const fn decimal_point(_locale: Locale) -> &'static str {
    "."
  }
}

#[cfg(feature = "alloc")]
pub(super) use names::am_pm;
#[cfg(feature = "alloc")]
pub(super) use names::decimal_point;
#[cfg(feature = "alloc")]
pub(super) use names::default_locale;
#[cfg(feature = "alloc")]
pub(super) use names::long_months;
#[cfg(feature = "alloc")]
pub(super) use names::long_weekdays;
#[cfg(feature = "alloc")]
pub(super) use names::short_months;
#[cfg(feature = "alloc")]
pub(super) use names::short_weekdays;
#[cfg(feature = "unstable-locales")]
use pure_rust_locales::locale_match;

/// Locale date pattern for the strftime date shorthand.
#[cfg(feature = "unstable-locales")]
#[allow(
  clippy::single_call_fn,
  reason = "selects the locale's date-only shorthand without exposing locale tables to the directive lexer"
)]
pub(super) const fn d_fmt(locale: Locale) -> &'static str {
  locale_match!(locale => LC_TIME::D_FMT)
}
/// Locale date-and-time pattern.
#[cfg(feature = "unstable-locales")]
#[allow(
  clippy::single_call_fn,
  reason = "selects the locale's combined date and time pattern without recreating it from separate patterns"
)]
pub(super) const fn d_t_fmt(locale: Locale) -> &'static str {
  locale_match!(locale => LC_TIME::D_T_FMT)
}
/// Locale time-of-day pattern.
#[cfg(feature = "unstable-locales")]
pub(super) const fn t_fmt(locale: Locale) -> &'static str {
  locale_match!(locale => LC_TIME::T_FMT)
}
/// Locale twelve-hour time pattern.
#[cfg(feature = "unstable-locales")]
#[allow(
  clippy::single_call_fn,
  reason = "keeps the locale's optional twelve-hour pattern distinct from the lexer's fallback to the regular time pattern"
)]
pub(super) const fn t_fmt_ampm(locale: Locale) -> &'static str {
  locale_match!(locale => LC_TIME::T_FMT_AMPM)
}
