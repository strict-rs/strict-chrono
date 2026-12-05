//! Public archived-type façade compile contracts.

use core::marker::PhantomData;
use core::mem::size_of;

use ::rkyv::Archived;
use ::rkyv::primitive::ArchivedUsize;
use strict_test_support::ComparisonFailure;
use strict_test_support::ensure_eq;

use crate::DateTime;
use crate::FixedOffset;
use crate::IsoWeek;
use crate::Month;
use crate::NaiveDate;
use crate::NaiveDateTime;
use crate::NaiveTime;
use crate::TimeDelta;
use crate::Utc;
use crate::Weekday;
use crate::rkyv as archive;

#[test]
fn rkyv_feature_exposes_every_archived_type() {
  let _: PhantomData<archive::ArchivedTimeDelta> = PhantomData::<Archived<TimeDelta>>;
  let _: PhantomData<archive::ArchivedDuration> = PhantomData::<Archived<TimeDelta>>;
  let _: PhantomData<archive::ArchivedNaiveDate> = PhantomData::<Archived<NaiveDate>>;
  let _: PhantomData<archive::ArchivedNaiveTime> = PhantomData::<Archived<NaiveTime>>;
  let _: PhantomData<archive::ArchivedNaiveDateTime> = PhantomData::<Archived<NaiveDateTime>>;
  let _: PhantomData<archive::ArchivedIsoWeek> = PhantomData::<Archived<IsoWeek>>;
  let _: PhantomData<archive::ArchivedUtc> = PhantomData::<Archived<Utc>>;
  let _: PhantomData<archive::ArchivedFixedOffset> = PhantomData::<Archived<FixedOffset>>;
  let _: PhantomData<archive::ArchivedMonth> = PhantomData::<Archived<Month>>;
  let _: PhantomData<archive::ArchivedWeekday> = PhantomData::<Archived<Weekday>>;
  let _: PhantomData<archive::ArchivedDateTime<Utc>> = PhantomData::<Archived<DateTime<Utc>>>;
  let _: PhantomData<archive::ArchivedDateTime<FixedOffset>> = PhantomData::<Archived<DateTime<FixedOffset>>>;
}

#[test]
fn archived_pointer_width_follows_the_selected_profile() -> Result<(), ComparisonFailure<usize, usize>> {
  let expected = if cfg!(feature = "rkyv-16") {
    2
  } else if cfg!(feature = "rkyv-64") {
    8
  } else {
    4
  };
  ensure_eq(
    size_of::<ArchivedUsize>(),
    expected,
    "explicit archive widths and the selector-free 32-bit default",
  )
  .map(drop)
}

#[test]
#[cfg(feature = "clock")]
fn rkyv_feature_exposes_local_archived_types() {
  use crate::Local;

  let _: PhantomData<archive::ArchivedLocal> = PhantomData::<Archived<Local>>;
  let _: PhantomData<archive::ArchivedDateTime<Local>> = PhantomData::<Archived<DateTime<Local>>>;
}
