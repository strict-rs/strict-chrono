//! Compare local calendar conversions and formatting against the platform date command.
#![cfg(all(unix, feature = "clock", feature = "std"))]

#[cfg(test)]
mod tests {
  use std::io;
  use std::path::Path;
  use std::process::Command;
  use std::process::Output;
  use std::thread;

  use chrono::DateTime;
  use chrono::Datelike as _;
  #[cfg(target_os = "linux")]
  use chrono::Days;
  use chrono::Local;
  use chrono::MappedLocalTime;
  use chrono::NaiveDate;
  use chrono::NaiveDateTime;
  use chrono::TimeDelta;
  use chrono::TimeZone as _;
  use chrono::Timelike as _;
  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_that;

  /// GNU date lives outside the system utilities directory on AIX.
  #[cfg(target_os = "aix")]
  const DATE_PATH: &str = "/opt/freeware/bin/date";
  /// The oracle requires GNU `date` and its `-d` and `--version` options. Systems that only
  /// provide a different command, such as macOS's `/bin/date`, can skip this comparison.
  #[cfg(not(target_os = "aix"))]
  const DATE_PATH: &str = "/usr/bin/date";

  /// Offset and calendar spelling returned by GNU date for a local datetime.
  const LOCAL_DISPLAY: &str = "%Y-%m-%d %H:%M:%S %:z";
  /// The numerical directives shared by GNU date and Chrono in the C locale.
  ///
  /// Weekday and month names and locale-specific composites (`%a`, `%A`, `%b`, `%B`, `%h`,
  /// `%c`, `%p`, `%r`, and `%x`) depend on the locale definitions. `%D` requests the fixed
  /// month/day/two-digit-year form instead of the locale's date. `%:z` compares the numeric
  /// offset because `%Z` can yield a timezone abbreviation in GNU date.
  #[cfg(target_os = "linux")]
  const FORMAT_FIELDS: &str = "d%d D%D F%F H%H I%I j%j k%k l%l m%m M%M q%q S%S T%T u%u U%U w%w W%W X%X y%y Y%Y z%:z";

  /// One input and the independent results from Chrono and the executable.
  #[derive(Debug)]
  struct DateReading {
    /// Local calendar fields supplied to both implementations.
    wall:    NaiveDateTime,
    /// Every candidate produced by the operating system timezone.
    mapping: MappedLocalTime<DateTime<Local>>,
    /// Process status, raw output streams, or the launch/read failure.
    output:  io::Result<Output>,
  }

  impl DateReading {
    /// Pass numerical fields independently of the formatter under test.
    fn observe(wall: NaiveDateTime, specification: &str) -> Self {
      let argument = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        wall.year(),
        wall.month(),
        wall.day(),
        wall.hour(),
        wall.minute(),
        wall.second()
      );
      let output = Command::new(DATE_PATH)
        .env("LANG", "C")
        .env("LC_ALL", "C")
        .arg("-d")
        .arg(argument)
        .arg(format!("+{specification}"))
        .output();
      Self {
        wall,
        mapping: Local.resolve_local_datetime(wall),
        output,
      }
    }

    /// The oracle accepts either candidate during a fall-back fold, since GNU date's choice
    /// need not match Chrono's earlier or later candidate on every transition. During a
    /// spring-forward gap no instant represents the wall time and GNU date emits no stdout.
    fn agrees(&self, render: impl Fn(&DateTime<Local>) -> String) -> bool {
      let Ok(ref output) = self.output else { return false };
      let matches = |instant: &DateTime<Local>| {
        output.status.success() && instant.naive_local() == Some(self.wall) && render(instant).as_bytes() == output.stdout
      };
      match self.mapping {
        MappedLocalTime::Single(ref instant) => matches(instant),
        MappedLocalTime::Ambiguous(ref first, ref last) => matches(first) || matches(last),
        MappedLocalTime::None => !output.status.success() && output.stdout.is_empty(),
      }
    }
  }

  /// Opening the oracle or validating the installed command can fail before sampling begins.
  #[derive(Debug, thiserror::Error)]
  enum OracleError {
    /// Filesystem or process failure.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The executable did not identify itself successfully.
    #[error(transparent)]
    Version(#[from] PredicateFailure<Output>),
  }

  /// An absent executable skips the suite. A completed run retains the version response and its
  /// samples.
  type OracleRun<Samples> = Result<Option<(Output, Samples)>, OracleError>;

  /// A failed oracle check retains the version response and every result it could observe.
  type OracleFailure<Samples> = PredicateFailure<OracleRun<Samples>>;

  /// Terminal result of comparing one batch with GNU date.
  type OracleTest<Samples> = Result<(), OracleFailure<Samples>>;

  /// Execute both suites under the same availability and exit-status contract.
  fn compare_with_date<Samples>(
    run: impl FnOnce() -> Samples,
    check: impl FnOnce(&Samples) -> bool,
  ) -> Result<OracleRun<Samples>, OracleFailure<Samples>> {
    let observations = (|| {
      if !Path::new(DATE_PATH).try_exists()? {
        return Ok(None);
      }
      let version = ensure_that(
        Command::new(DATE_PATH).arg("--version").output()?,
        "date --version succeeds",
        |output| output.status.success(),
      )?;
      Ok(Some((version, run())))
    })();
    ensure_that(
      observations,
      "the available date command agrees with the requested Chrono readings",
      |observed| {
        observed
          .as_ref()
          .is_ok_and(|available| available.as_ref().is_none_or(|completed| check(&completed.1)))
      },
    )
  }

  /// Sample each hour through the following January 1, including the last reading.
  #[allow(
    clippy::single_call_fn,
    reason = "keeps the inclusive hourly sampling and calendar bounds separate from thread launch and join"
  )]
  fn sample_year(year: i32) -> Option<Vec<DateReading>> {
    let january = |january_year| NaiveDate::from_ymd_opt(january_year, 1, 1)?.and_hms_opt(0, 5, 1);
    let mut wall = january(year)?;
    let last = january(year.checked_add(1)?)?;
    let step = TimeDelta::try_hours(1)?;
    let mut samples = Vec::new();
    while wall <= last {
      samples.push(DateReading::observe(wall, LOCAL_DISPLAY));
      wall = wall.checked_add_signed(step)?;
    }
    Some(samples)
  }

  /// Launch and join outcomes retain both OS errors and the complete output of each year.
  type SampledYear = io::Result<thread::Result<Option<Vec<DateReading>>>>;

  #[test]
  fn try_verify_against_date_command() -> OracleTest<Vec<SampledYear>> {
    let years = [1975, 1976, 1977, 2020, 2021, 2022, 2073, 2074, 2075, 2076, 2077];
    compare_with_date(|| {
      let workers = years.map(|year| thread::Builder::new().name(year.to_string()).spawn(move || sample_year(year)));
      workers.into_iter().map(|launch| launch.map(thread::JoinHandle::join)).collect()
    }, |results: &Vec<SampledYear>| results.iter().all(|worker| {
      matches!(*worker, Ok(Ok(Some(ref samples))) if !samples.is_empty() && samples.iter().all(|sample| sample.agrees(|instant| format!("{instant}\n"))))
    })).map(drop)
  }

  #[cfg(target_os = "linux")]
  #[test]
  fn try_verify_against_date_command_format() -> OracleTest<Option<Vec<DateReading>>> {
    compare_with_date(
      || {
        let mut wall = NaiveDate::from_ymd_opt(1970, 1, 1)?.and_hms_opt(12, 11, 13)?;
        let mut samples = Vec::new();
        while wall.year() < 2008 {
          samples.push(DateReading::observe(wall, FORMAT_FIELDS));
          wall = wall.checked_add_days(Days::new(55))?;
        }
        Some(samples)
      },
      |readings| {
        readings.as_ref().is_some_and(|samples| {
          !samples.is_empty()
            && samples
              .iter()
              .all(|sample| sample.agrees(|instant| format!("{}\n", instant.format_with_pattern(FORMAT_FIELDS))))
        })
      },
    )
    .map(drop)
  }
}
