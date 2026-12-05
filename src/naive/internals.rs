//! Internal helper types for working with dates.

use core::fmt;

use crate::calendar_entry;

/// Expose the calendar class to the standalone benchmark only when its feature is selected.
macro_rules! year_flags {
  ($visibility:vis) => {
    /// Gregorian dominical letter, packed into the low four bits of `NaiveDate`, `Mdf`, and
    /// `IsoWeek`. The fourteen classes distinguish common and leap years starting on each weekday.
    ///
    /// In `LWWW`, `L` is one for a common year, which lets the ordinal check use a single limit.
    /// `WWW` is the nonzero weekday code for the preceding December 31. Adding the one-based
    /// ordinal advances directly from that weekday to the weekday of the date.
    #[derive(PartialEq, Eq, Copy, Clone, Hash)]
    $visibility struct YearFlags(pub(super) u8);

    impl YearFlags {
      /// Classify a proleptic Gregorian year in its repeating 400-year cycle.
      #[inline]
      #[must_use]
      $visibility const fn from_year(year: i32) -> Self {
        let phase = year.rem_euclid(400).cast_unsigned();
        let &[ref earlier @ .., final_year] = YEAR_TO_FLAGS;
        match calendar_entry(earlier, phase) {
          Some(class) => *class,
          None => final_year, // Phase 399 is the cycle's final year, including year -1.
        }
      }
    }
  };
}

#[cfg(feature = "__internal_bench")]
year_flags!(pub);
#[cfg(not(feature = "__internal_bench"))]
year_flags!(pub(super));

/// The Gregorian 400-year cycle, indexed at runtime by the Euclidean remainder of the year.
/// January 1 of year zero was Saturday. The stored preceding Friday has weekday code four.
const YEAR_TO_FLAGS: &[YearFlags; 400] = &{
  let mut classes = [YearFlags(0); 400];
  let mut remaining = classes.as_mut_slice();
  let mut phase = 0_u16;
  let mut preceding = 4_u8;
  while let Some((class, tail)) = remaining.split_first_mut() {
    let leap = phase.is_multiple_of(4) && (!phase.is_multiple_of(100) || phase == 0);
    let common_bit = if leap { 0 } else { 8 };
    *class = YearFlags(common_bit | preceding);
    // Keep the packed weekday in 1..=7, with Monday represented by seven.
    let extra_day = if leap { 1 } else { 0 };
    preceding = preceding.saturating_add(extra_day).rem_euclid(7).saturating_add(1);
    phase = phase.saturating_add(1);
    remaining = tail;
  }
  classes
};

impl YearFlags {
  /// The four flag bits in the storage word used by dates and ISO weeks.
  pub(super) const fn bits(self) -> u32 {
    u32::from_le_bytes([self.0, 0, 0, 0])
  }

  /// Length of this Gregorian year in days.
  #[inline]
  pub(super) const fn ndays(self) -> u32 {
    366_u32.saturating_sub(self.bits() >> 3)
  }

  /// Offset from the year's ordinal numbering to its ISO week numbering.
  #[inline]
  pub(super) const fn isoweek_delta(self) -> u32 {
    let weekday = self.bits() & 0b0111;
    if weekday < 3 {
      weekday.saturating_add(7)
    } else {
      weekday
    }
  }

  /// Number of ISO weeks in this year class.
  #[inline]
  pub(super) const fn nisoweeks(self) -> u32 {
    52_u32.saturating_add((0b0000_0100_0000_0110_u32.unbounded_shr(self.bits())) & 1)
  }
}

impl fmt::Debug for YearFlags {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let Self(flags) = *self;
    match flags {
      0o15 => "A".fmt(f),
      0o05 => "AG".fmt(f),
      0o14 => "B".fmt(f),
      0o04 => "BA".fmt(f),
      0o13 => "C".fmt(f),
      0o03 => "CB".fmt(f),
      0o12 => "D".fmt(f),
      0o02 => "DC".fmt(f),
      0o11 => "E".fmt(f),
      0o01 => "ED".fmt(f),
      0o10 => "F?".fmt(f),
      0o00 => "FE?".fmt(f), // non-canonical
      0o17 => "F".fmt(f),
      0o07 => "FE".fmt(f),
      0o16 => "G".fmt(f),
      0o06 => "GF".fmt(f),
      _ => write!(f, "YearFlags({flags})"),
    }
  }
}

/// Largest packed month, day, and leap flag used to index the validation table.
// `(366 << 1) | 1` would be day 366 in a non-leap year
const MAX_MDL: usize = (12 << 6) | (31 << 1) | 1;

/// Sentinel for an invalid month and day in the ordinal lookup.
// The next table are adjustment values to convert a date encoded as month-day-leapyear to
// ordinal-leapyear. OL = MDL - adjustment.
// Dates that do not exist are encoded as `XX`.
const XX: u8 = 0;
/// Precomputed differences from packed month/day/leap indices to ordinal indices.
const MDL_TO_OL: &[u8; MAX_MDL + 1] = &[
  XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX,
  XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, XX, // 0
  XX, XX, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
  64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, // 1
  XX, XX, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
  66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, XX, XX, XX, XX, XX, // 2
  XX, XX, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74,
  72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, // 3
  XX, XX, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76,
  74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, XX, XX, // 4
  XX, XX, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80,
  78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, // 5
  XX, XX, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82,
  80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, XX, XX, // 6
  XX, XX, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86,
  84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, // 7
  XX, XX, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88,
  86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, // 8
  XX, XX, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90,
  88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, XX, XX, // 9
  XX, XX, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94,
  92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, // 10
  XX, XX, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96,
  94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, XX, XX, // 11
  XX, XX, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98,
  100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98, 100, 98,
  100, 98, 100, // 12
];

/// Ordinal-to-month/day corrections through November 30, indexed by `(ordinal << 1) | common_year`.
/// The first two entries have no valid ordinal. The largest key represents ordinal 335 in a
/// leap year. December needs no table entries because its day is the distance from the end of
/// the year, counted back from December 31.
const OL_TO_MDL: &[u8; (335 << 1) + 1] = &[
  0, 0, // 0
  64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
  64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, // 1
  66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
  66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, // 2
  74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72,
  74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, 74, 72, // 3
  76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74,
  76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, 76, 74, // 4
  80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78,
  80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, 80, 78, // 5
  82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80,
  82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, 82, 80, // 6
  86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84,
  86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, 86, 84, // 7
  88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86,
  88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, 88, 86, // 8
  90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88,
  90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, 90, 88, // 9
  94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92,
  94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, 94, 92, // 10
  96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94,
  96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, 96, 94, // 11
];

/// Month, day of month and year flags: `(month << 9) | (day << 4) | flags`
/// `M_MMMD_DDDD_LFFF`
///
/// The whole bits except for the least 3 bits are referred as `Mdl` (month, day of month, and leap
/// year flag), which is an index to the `MDL_TO_OL` lookup table.
///
/// The conversion between the packed calendar date (`Mdf`) and the ordinal date (`NaiveDate`) is
/// based on the moderately-sized lookup table (~1.5KB) and the packed representation is chosen for
/// efficient lookup.
///
/// The methods of `Mdf` validate their inputs as late as possible. Dates that can't exist, like
/// February 30, can still be represented. This allows the validation to be combined with the final
/// table lookup, which is good for performance.
#[derive(PartialEq, PartialOrd, Copy, Clone)]
pub(super) struct Mdf(u32);

impl Mdf {
  /// Makes a new `Mdf` value from month, day and `YearFlags`.
  ///
  /// This method doesn't fully validate the range of the `month` and `day` parameters, only as
  /// much as what can't be deferred until later. The year `flags` are trusted to be correct.
  ///
  /// # Errors
  ///
  /// Returns `None` if `month > 12` or `day > 31`.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "keeps month and day bit-width validation at the packed representation boundary before calendar validation"
  )]
  pub(super) const fn new(month: u32, day: u32, flags: YearFlags) -> Option<Self> {
    if month <= 12 && day <= 31 {
      Some(Self((month << 9) | (day << 4) | flags.bits()))
    } else {
      None
    }
  }

  /// Decode the one-based ordinal of an existing date under its own year flags.
  ///
  /// The ordinal must already be valid and the flags must come from the same year. A valid key
  /// past the lookup table belongs to December.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "keeps ordinal lookup, the December fallback and packed field layout in the same representation owner"
  )]
  pub(super) const fn from_ordinal(ordinal: u32, flags: YearFlags) -> Self {
    let key = (ordinal << 1) | (flags.bits() >> 3);
    if let Some(&correction) = calendar_entry(OL_TO_MDL, key) {
      Self((key.saturating_add(u32::from_le_bytes([correction, 0, 0, 0])) << 3) | flags.bits())
    } else {
      let day = ordinal.saturating_sub(flags.ndays().saturating_sub(31));
      Self((12 << 9) | (day << 4) | flags.bits())
    }
  }

  /// Returns the month of this `Mdf`.
  #[inline]
  pub(super) const fn month(self) -> u32 {
    self.0 >> 9
  }

  /// Month and day in calendar order, independent of the year class.
  pub(super) const fn month_and_day(self) -> u32 {
    self.0 >> 4
  }

  /// Replaces the month of this `Mdf`, keeping the day and flags.
  ///
  /// # Errors
  ///
  /// Returns `None` if `month > 12`.
  #[inline]
  pub(super) const fn with_month(self, month: u32) -> Option<Self> {
    if month > 12 {
      return None;
    }

    Some(Self((self.0 & 0b1_1111_1111) | (month << 9)))
  }

  /// Returns the day of this `Mdf`.
  #[inline]
  pub(super) const fn day(self) -> u32 {
    (self.0 >> 4) & 0b1_1111
  }

  /// Replaces the day of this `Mdf`, keeping the month and flags.
  ///
  /// # Errors
  ///
  /// Returns `None` if `day > 31`.
  #[inline]
  pub(super) const fn with_day(self, day: u32) -> Option<Self> {
    if day > 31 {
      return None;
    }

    Some(Self((self.0 & !0b1_1111_0000) | (day << 4)))
  }

  /// Replaces the flags of this `Mdf`, keeping the month and day.
  #[inline]
  pub(super) const fn with_flags(self, flags: YearFlags) -> Self {
    Self((self.0 & !0b1111) | flags.bits())
  }

  /// Returns the ordinal that corresponds to this `Mdf`.
  ///
  /// This does a table lookup to calculate the corresponding ordinal. It will return an error if
  /// the `Mdl` turns out not to be a valid date.
  ///
  /// # Errors
  ///
  /// Returns `None` if `month == 0` or `day == 0`, or if a the given day does not exist in the
  /// given month.
  #[inline]
  #[allow(
    clippy::single_call_fn,
    reason = "owns decoding and calendar validation for the packed month-day-flags value"
  )]
  pub(super) const fn ordinal(self) -> Option<u32> {
    let key = self.0 >> 3;
    let correction = *crate::try_opt!(calendar_entry(MDL_TO_OL, key));
    if correction == XX {
      return None;
    }
    let ordinal_and_leap = crate::try_opt!(key.checked_sub(u32::from_le_bytes([correction, 0, 0, 0])));
    Some(ordinal_and_leap >> 1)
  }

  /// Returns the year flags of this `Mdf`.
  #[inline]
  pub(super) const fn year_flags(self) -> YearFlags {
    let [low, ..] = self.0.to_le_bytes();
    YearFlags(low & 0b1111)
  }

  /// Returns the ordinal that corresponds to this `Mdf`, encoded as a value including year flags.
  ///
  /// This does a table lookup to calculate the corresponding ordinal. It will return an error if
  /// the `Mdl` turns out not to be a valid date.
  ///
  /// # Errors
  ///
  /// Returns `None` if `month == 0` or `day == 0`, or if a the given day does not exist in the
  /// given month.
  #[inline]
  pub(super) const fn ordinal_and_flags(self) -> Option<i32> {
    let ordinal = crate::try_opt!(self.ordinal());
    Some(((ordinal << 4) | self.year_flags().bits()).cast_signed())
  }
}

impl fmt::Debug for Mdf {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let Self(mdf) = *self;
    write!(
      f,
      "Mdf(({} << 9) | ({} << 4) | {:#04o} /*{:?}*/)",
      mdf >> 9,
      (mdf >> 4) & 0b1_1111,
      mdf & 0b1111,
      self.year_flags()
    )
  }
}

#[cfg(test)]
mod tests {
  use super::Mdf;
  use super::YearFlags;
  use crate::naive::tests::YEAR_CLASSES;

  /// Packed class and month and week lengths across the reference Gregorian years.
  fn year_rules() -> [(YearFlags, u32, u32); 14] {
    YEAR_CLASSES.map(|(_, flags, _, february, weeks)| (flags, february, weeks))
  }

  #[test]
  fn gregorian_years_repeat_across_centuries_and_year_zero() -> crate::ComparisonTest<[u32; 13]> {
    let calendar_years = [2014, 2012, 2000, 1900, 1600, 1, 0, -1, -4, -99, -100, -399, -400];
    strict_test_support::ensure_eq(
      calendar_years.map(|year| YearFlags::from_year(year).ndays()),
      [365, 366, 366, 365, 366, 365, 366, 365, 366, 365, 365, 365, 366],
      "Gregorian year lengths on both sides of year zero",
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Calendar class, February length, and the number of weeks in the adjacent ISO year.
  type YearRule = (YearFlags, u32, u32);

  #[test]
  fn dominical_letters_determine_february_and_the_number_of_iso_weeks() -> crate::PredicateTest<[YearRule; 14]> {
    strict_test_support::ensure_that(
      year_rules(),
      "each year class determines its leap day and final ISO week",
      |classes| {
        classes
          .iter()
          .all(|&(flags, february, weeks)| flags.ndays() == 337_u32.saturating_add(february) && flags.nisoweeks() == weeks)
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Return the expected one-based ordinal by counting the lengths of the preceding months.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps the independent month-length oracle separate from the lookup-table comparison and its subjects"
  )]
  fn counted_ordinal(february: u32, month: u32, day: u32) -> Option<u32> {
    let lengths = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let index = usize::try_from(month.checked_sub(1)?).ok()?;
    let (preceding, &[limit, ..]) = lengths.split_at_checked(index)? else {
      return None;
    };
    (1..=limit)
      .contains(&day)
      .then(|| preceding.iter().copied().fold(day, u32::saturating_add))
  }

  /// Year class, requested calendar fields, packed result and independently counted ordinal.
  type PackedDay = (YearFlags, u32, u32, Option<Mdf>, Option<u32>);

  #[test]
  fn packed_calendar_fields_validate_at_ordinal_conversion() -> Result<(), strict_test_support::PredicateFailure<PackedDay>> {
    let months = year_rules()
      .into_iter()
      .flat_map(|(flags, february, _)| (0..=16).chain([u32::MAX]).map(move |month| (flags, february, month)));
    let mut cases = months.flat_map(|(flags, february, month)| {
      (0..=1024).chain([u32::MAX]).map(move |day| {
        (
          flags,
          month,
          day,
          Mdf::new(month, day, flags),
          counted_ordinal(february, month, day),
        )
      })
    });
    cases.try_for_each(|sample| {
      strict_test_support::ensure_that(
        sample,
        "month and day survive packing and every valid ordinal decodes to the same fields",
        |&(flags, month, day, packed, ordinal)| {
          packed.is_some() == (month <= 12 && day <= 31)
            && packed.and_then(Mdf::ordinal) == ordinal
            && packed.is_none_or(|fields| fields.month() == month && fields.day() == day && fields.year_flags() == flags)
            && ordinal.is_none_or(|number| Some(Mdf::from_ordinal(number, flags)) == packed)
        },
      )
      .map(drop)
    })
  }

  /// Original packed reading and both the changed and independently constructed result.
  type ChangedDay = (YearFlags, u32, u32, Option<Mdf>, Option<Mdf>);

  #[test]
  fn replacements_preserve_the_other_field_and_the_year_flags() -> Result<(), strict_test_support::PredicateFailure<ChangedDay>> {
    let originals = year_rules().into_iter().flat_map(|(flags, february, _)| {
      [
        (1, 1),
        (1, 31),
        (2, 1),
        (2, february),
        (2, february.saturating_add(1)),
        (12, 31),
      ]
      .into_iter()
      .map(move |(month, day)| (flags, month, day))
    });
    let recorded_change = |flags, month, day, changed| (flags, month, day, changed, Mdf::new(month, day, flags));
    let mut cases = originals.flat_map(|(flags, month, day)| {
      let origin = Mdf::new(month, day, flags);
      let months =
        (0..=16).map(move |replacement| recorded_change(flags, replacement, day, origin.and_then(|fields| fields.with_month(replacement))));
      let days = (0..=1024)
        .map(move |replacement| recorded_change(flags, month, replacement, origin.and_then(|fields| fields.with_day(replacement))));
      months.chain(days)
    });
    cases.try_for_each(|sample| {
      strict_test_support::ensure_that(
        sample,
        "a field replacement keeps the other calendar fields, even for an impossible day",
        |&(_, _, _, actual, expected)| actual == expected,
      )
      .map(drop)
    })
  }
}
