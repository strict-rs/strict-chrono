//! Rust parser of `ZoneInfoDb`(`tzdata`) on Android and `OpenHarmony`
//!
//! Ported from: <https://android.googlesource.com/platform/prebuilts/fullsdk/sources/+/refs/heads/androidx-appcompat-release/android-34/com/android/i18n/timezone/ZoneInfoDb.java>
use std::ffi::CStr;
#[cfg(any(target_os = "android", target_env = "ohos"))]
use std::fs::File;
use std::io::Error;
use std::io::ErrorKind;
use std::io::Read;
use std::io::Result;
use std::io::Seek;
use std::io::SeekFrom;

/// Get timezone data from the `tzdata` file of HarmonyOS NEXT.
#[cfg(target_env = "ohos")]
pub(crate) fn for_zone(tz_string: &str) -> Result<Option<Vec<u8>>> {
  let mut file = File::open("/system/etc/zoneinfo/tzdata")?;
  find_tz_data::<OHOS_ENTRY_LEN>(&mut file, tz_string.as_bytes())
}

/// Get timezone data from the `tzdata` file of Android.
#[cfg(target_os = "android")]
pub(crate) fn for_zone(tz_string: &str) -> Result<Option<Vec<u8>>> {
  let mut file = open_android_tz_data_file()?;
  find_tz_data::<ANDROID_ENTRY_LEN>(&mut file, tz_string.as_bytes())
}

/// Open the `tzdata` file of Android from the environment variables.
#[cfg(target_os = "android")]
fn open_android_tz_data_file() -> Result<File> {
  for (env_var, path) in [
    // Default root path: /apex/com.android.tzdata
    ("ANDROID_TZDATA_ROOT", "etc/tz"),
    // Default root path: /data
    ("ANDROID_DATA", "misc/zoneinfo/current"),
    // Default root path: /system
    ("ANDROID_ROOT", "usr/share/zoneinfo"),
  ] {
    if let Some(root) = std::env::var_os(env_var)
      && let Ok(file) = File::open(std::path::Path::new(&root).join(path).join("tzdata"))
    {
      return Ok(file);
    }
  }
  Err(Error::from(ErrorKind::NotFound))
}

/// Get timezone data from the `tzdata` file reader
#[cfg(any(test, target_env = "ohos", target_os = "android"))]
fn find_tz_data<const ENTRY_LEN: usize>(mut reader: impl Read + Seek, tz_name: &[u8]) -> Result<Option<Vec<u8>>> {
  let header = TzDataHeader::new(&mut reader)?;
  let index = TzDataIndexes::new::<ENTRY_LEN>(&mut reader, &header)?;
  index
    .find_timezone(tz_name)
    .map(|entry| entry.read_data(&mut reader, &header))
    .transpose()
}

/// Read only the requested section, growing the buffer as bytes arrive from the file.
fn read_section(reader: &mut (impl Read + Seek), start: u64, length: u32) -> Result<Vec<u8>> {
  reader.seek(SeekFrom::Start(start)).map(drop)?;
  let mut section = reader.take(u64::from(length));
  let mut bytes = Vec::new();
  section.read_to_end(&mut bytes).map(drop)?;
  if section.limit() == 0 {
    Ok(bytes)
  } else {
    Err(ErrorKind::UnexpectedEof.into())
  }
}

/// Header of the `tzdata` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TzDataHeader {
  /// Five-byte IANA database version.
  version:        [u8; 5],
  /// Absolute byte offset of the fixed-width index records.
  index_offset:   u32,
  /// Absolute byte offset from which individual zone payloads are addressed.
  data_offset:    u32,
  /// First byte following the zone-payload section.
  zonetab_offset: u32,
}

impl TzDataHeader {
  /// Parse the header of the `tzdata` file.
  fn new(mut reader: impl Read) -> Result<Self> {
    let mut magic = [0; TZDATA_VERSION_LEN];
    reader.read_exact(&mut magic)?;
    let [b't', b'z', b'd', b'a', b't', b'a', version @ .., 0] = magic else {
      return Err(Error::other("invalid tzdata header magic"));
    };
    let mut read_offset = || -> Result<u32> {
      let mut bytes = [0; 4];
      reader.read_exact(&mut bytes)?;
      Ok(u32::from_be_bytes(bytes))
    };
    let index_offset = read_offset()?;
    let data_offset = read_offset()?;
    let zonetab_offset = read_offset()?;
    if index_offset < 24 || index_offset > data_offset || data_offset > zonetab_offset {
      return Err(Error::new(ErrorKind::InvalidData, "tzdata section offsets are out of order"));
    }

    Ok(Self {
      version,
      index_offset,
      data_offset,
      zonetab_offset,
    })
  }
}

/// Indexes of the `tzdata` file.
#[derive(Debug)]
struct TzDataIndexes {
  /// Records ordered by their zone designations.
  indexes: Vec<TzDataIndex>,
}

impl TzDataIndexes {
  /// Create a new `TzDataIndexes` from the `tzdata` file reader.
  fn new<const ENTRY_LEN: usize>(mut reader: impl Read + Seek, header: &TzDataHeader) -> Result<Self> {
    let bytes = read_section(
      &mut reader,
      u64::from(header.index_offset),
      header.data_offset.abs_diff(header.index_offset),
    )?;
    // A trailing partial record is not an index entry. Split out complete records before
    // decoding names and offsets so an incomplete entry cannot reach the field readers.
    Ok(Self {
      indexes: bytes
        .as_chunks::<ENTRY_LEN>()
        .0
        .iter()
        .filter_map(|chunk| {
          let (field, positions) = chunk.split_first_chunk::<TZ_NAME_LEN>()?;
          let name = CStr::from_bytes_until_nul(field).ok()?;
          let (offset, tail) = positions.split_first_chunk()?;
          Some(TzDataIndex {
            name:   name.to_bytes().into(),
            offset: u32::from_be_bytes(*offset),
            length: u32::from_be_bytes(*tail.first_chunk()?),
          })
        })
        .collect(),
    })
  }

  /// Find a timezone by name.
  fn find_timezone(&self, timezone: &[u8]) -> Option<&TzDataIndex> {
    // timezones in tzdata are sorted by name.
    let index = self.indexes.binary_search_by(|entry| entry.name.as_ref().cmp(timezone)).ok()?;
    self.indexes.get(index)
  }
}

/// Index entry of the `tzdata` file.
#[derive(Debug)]
struct TzDataIndex {
  /// Zone designation without the terminating NUL or alignment padding.
  name:   Box<[u8]>,
  /// Offset relative to the start of the data section.
  offset: u32,
  /// Number of bytes in this zone's payload.
  length: u32,
}

impl TzDataIndex {
  /// Read this record's payload without crossing into the following zone table.
  fn read_data(&self, reader: &mut (impl Read + Seek), header: &TzDataHeader) -> Result<Vec<u8>> {
    let position = u64::from(header.data_offset).saturating_add(u64::from(self.offset));
    if position.saturating_add(u64::from(self.length)) > u64::from(header.zonetab_offset) {
      return Err(Error::new(
        ErrorKind::InvalidData,
        "zone payload extends outside the tzdata section",
      ));
    }
    read_section(reader, position, self.length)
  }
}

/// Ohos tzdata index entry size: `name + offset + length`
#[cfg(any(test, target_env = "ohos"))]
const OHOS_ENTRY_LEN: usize = TZ_NAME_LEN + 2 * size_of::<u32>();
/// Android tzdata index entry size: `name + offset + length + raw_utc_offset(legacy)`:
/// [reference](https://android.googlesource.com/platform/prebuilts/fullsdk/sources/+/refs/heads/androidx-appcompat-release/android-34/com/android/i18n/timezone/ZoneInfoDb.java#271)
#[cfg(any(test, target_os = "android"))]
const ANDROID_ENTRY_LEN: usize = TZ_NAME_LEN + 3 * size_of::<u32>();
/// The database reserves 40 bytes for each id.
const TZ_NAME_LEN: usize = 40;
/// Size of the version string in the header of `tzdata` file.
/// e.g. `tzdata2024b\0`
const TZDATA_VERSION_LEN: usize = 12;

#[cfg(test)]
mod tests {
  use std::fs::read;
  use std::io;
  use std::io::Cursor;
  use std::io::ErrorKind;

  use super::ANDROID_ENTRY_LEN;
  use super::OHOS_ENTRY_LEN;
  use super::TzDataHeader;
  use super::TzDataIndex;
  use super::TzDataIndexes;
  use super::find_tz_data;
  #[cfg(any(target_os = "android", target_env = "ohos"))]
  use super::for_zone;

  #[test]
  fn follows_a_padded_index_and_relative_payload_offset() -> crate::PredicateTest<io::Result<Option<Vec<u8>>>> {
    let mut archive = b"tzdata2024a\0".to_vec();
    for position in [32_u32, 80, 85] {
      archive.extend_from_slice(&position.to_be_bytes());
    }
    archive.extend_from_slice(&[0; 8]);
    archive.extend_from_slice(b"Sample/Zone");
    archive.extend_from_slice(&[0; 29]);
    archive.extend_from_slice(&1_u32.to_be_bytes());
    archive.extend_from_slice(&4_u32.to_be_bytes());
    archive.extend_from_slice(b"?TZif");
    let found = find_tz_data::<OHOS_ENTRY_LEN>(Cursor::new(archive), b"Sample/Zone");
    strict_test_support::ensure_that(
      found,
      "the index starts at its declared offset and the record offset is relative to the data",
      |result| matches!(result, Ok(Some(bytes)) if bytes.as_slice() == b"TZif"),
    )
    .map(drop)
    .map_err(Box::new)
  }

  /// Lookups for an unterminated name field and the following complete name field.
  type AdjacentRecords = [io::Result<Option<Vec<u8>>>; 2];

  #[test]
  fn unterminated_zone_names_do_not_absorb_the_next_index_record() -> crate::PredicateTest<AdjacentRecords> {
    let mut bytes = b"tzdata2024a\0".to_vec();
    for position in [24_u32, 120, 124] {
      bytes.extend_from_slice(&position.to_be_bytes());
    }
    let unterminated = [b'A'; super::TZ_NAME_LEN];
    bytes.extend(unterminated);
    bytes.extend([0; 8]);
    bytes.extend(*b"Sample/Zone");
    bytes.extend([0; 29]);
    bytes.extend(0_u32.to_be_bytes());
    bytes.extend(4_u32.to_be_bytes());
    bytes.extend(*b"TZif");

    let readings = [unterminated.as_slice(), b"Sample/Zone"].map(|name| find_tz_data::<OHOS_ENTRY_LEN>(Cursor::new(&bytes), name));
    strict_test_support::ensure_that(
      readings,
      "an index entry must terminate its own name, and the next entry remains searchable",
      |rows| {
        let [invalid, valid] = rows.each_ref();
        matches!(*invalid, Ok(None)) && matches!(*valid, Ok(Some(ref payload)) if payload.as_slice() == b"TZif")
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  fn test_tzdata_index_partial_entry() -> Result<(), strict_test_support::PredicateFailure<io::Result<TzDataIndexes>>> {
    let mut bytes = b"tzdata2024a\0".to_vec();
    for offset in [24_u32, 44, 100] {
      bytes.extend_from_slice(&offset.to_be_bytes());
    }
    bytes.extend_from_slice(&[0_u8; 20]);
    let mut file = Cursor::new(bytes);
    let index = TzDataHeader::new(&mut file).and_then(|header| TzDataIndexes::new::<OHOS_ENTRY_LEN>(file, &header));
    strict_test_support::ensure_that(index, "a trailing partial record cannot supply a timezone entry", |result| {
      result.as_ref().is_ok_and(|found| found.indexes.is_empty())
    })
    .map(drop)
  }

  /// Header, searchable index and direct and indexed reads of a real timezone database.
  #[derive(Debug)]
  struct DatabaseReading {
    /// Header and declared section boundaries.
    header:  TzDataHeader,
    /// Index used to locate the two known zone names.
    records: TzDataIndexes,
    /// Read from the selected record.
    indexed: io::Result<Option<Vec<u8>>>,
    /// Read through the public platform helper's database path.
    found:   io::Result<Option<Vec<u8>>>,
    /// A lookup for the fixture's unknown zone name.
    missing: io::Result<Option<Vec<u8>>>,
  }

  /// The release name and the starts of the data and name table after the index.
  type ArchiveSections = ([u8; 5], u32, u32);

  /// Read the two platform record formats through the same file, index and payload entry points.
  fn check_database<const ENTRY_LEN: usize>(
    path: &str,
    (version, data_offset, zonetab_offset): ArchiveSections,
    count: usize,
    length: usize,
    absent_name: &[u8],
  ) -> crate::CheckedSample<io::Result<DatabaseReading>> {
    let observation = (|| {
      let bytes = read(path)?;
      let mut source = Cursor::new(bytes.as_slice());
      let header = TzDataHeader::new(&mut source)?;
      let records = TzDataIndexes::new::<ENTRY_LEN>(&mut source, &header)?;
      let indexed = records
        .find_timezone(b"Asia/Shanghai")
        .map(|entry| entry.read_data(&mut source, &header))
        .transpose();
      let found = find_tz_data::<ENTRY_LEN>(Cursor::new(bytes.as_slice()), b"Asia/Shanghai");
      let missing = find_tz_data::<ENTRY_LEN>(Cursor::new(bytes.as_slice()), absent_name);
      Ok(DatabaseReading {
        header,
        records,
        indexed,
        found,
        missing,
      })
    })();
    let expected = TzDataHeader {
      version,
      index_offset: 24,
      data_offset,
      zonetab_offset,
    };
    let matches_archive = |reading: &DatabaseReading| {
      let (&Ok(Some(ref indexed)), &Ok(Some(ref found))) = (&reading.indexed, &reading.found) else {
        return false;
      };
      reading.header == expected
        && reading.records.indexes.len() == count
        && reading.records.find_timezone(b"Pacific/Noumea").is_some()
        && indexed == found
        && found.len() == length
        && found.starts_with(b"TZif")
        && matches!(reading.missing, Ok(None))
    };
    strict_test_support::ensure_that(
      observation,
      "header, zone designations and binary payload agree through both lookup paths",
      |result| result.as_ref().is_ok_and(matches_archive),
    )
    .map_err(Box::new)
  }

  #[test]
  fn openharmony_database_reads_named_zones_and_reports_missing_names() -> crate::PredicateTest<io::Result<DatabaseReading>> {
    check_database::<OHOS_ENTRY_LEN>("tests/ohos/tzdata", (*b"2024a", 21_240, 272_428), 442, 393, b"Asia/Sjasdfai").map(drop)
  }

  #[test]
  fn android_database_reads_named_zones_and_reports_missing_names() -> crate::PredicateTest<io::Result<DatabaseReading>> {
    check_database::<ANDROID_ENTRY_LEN>("tests/android/tzdata", (*b"2021a", 30_860, 491_837), 593, 573, b"Asia/S000000i").map(drop)
  }

  #[test]
  fn test_invalid_tzdata_header() -> Result<(), strict_test_support::PredicateFailure<io::Result<TzDataHeader>>> {
    strict_test_support::ensure_that(
      TzDataHeader::new(b"tzdaaa2024aaaaaaaaaaaaaaa\0".as_slice()),
      "invalid tzdata magic",
      |observed| matches!(*observed, Err(ref cause) if cause.kind() == ErrorKind::Other),
    )
    .map(drop)
  }

  /// Reversed header and the native failures returned by two out-of-bounds payload reads.
  type InvalidSections = (io::Result<TzDataHeader>, [io::Result<Vec<u8>>; 2]);

  #[test]
  fn rejects_reversed_sections_truncated_payloads_and_records_past_zonetab() -> crate::PredicateTest<InvalidSections> {
    let mut reversed = b"tzdata2024a\0".to_vec();
    for offset in [32_u32, 24, 60] {
      reversed.extend_from_slice(&offset.to_be_bytes());
    }
    let header = TzDataHeader {
      version:        *b"2024a",
      index_offset:   24,
      data_offset:    24,
      zonetab_offset: 26,
    };
    let mut truncated = Cursor::new([0_u8; 25]);
    let sections = [2, 3].map(|length| {
      TzDataIndex {
        name: b"Sample".as_slice().into(),
        offset: 0,
        length,
      }
      .read_data(&mut truncated, &header)
    });
    strict_test_support::ensure_that(
      (TzDataHeader::new(reversed.as_slice()), sections),
      "invalid offsets and truncated bytes have distinct I/O error kinds",
      |&(ref result, [ref short, ref crossed])| {
        matches!(result,Err(cause) if cause.kind() == ErrorKind::InvalidData)
          && matches!(short,Err(cause) if cause.kind() == ErrorKind::UnexpectedEof)
          && matches!(crossed,Err(cause) if cause.kind() == ErrorKind::InvalidData)
      },
    )
    .map(drop)
    .map_err(Box::new)
  }

  #[test]
  #[cfg(any(target_os = "android", target_env = "ohos"))]
  fn system_database_contains_shanghai() -> crate::PredicateTest<io::Result<Option<Vec<u8>>>> {
    strict_test_support::ensure_that(
      for_zone("Asia/Shanghai"),
      "system timezone database supplies the Shanghai zone",
      |found| matches!(found,Ok(Some(bytes)) if bytes.starts_with(b"TZif")),
    )
    .map(drop)
    .map_err(Box::new)
  }
}
