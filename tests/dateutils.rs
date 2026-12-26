#![cfg(all(unix, feature = "clock", feature = "std"))]

use std::path;
use std::process;
use std::thread;

use chrono::Datelike;
#[cfg(target_os = "linux")]
use chrono::Days;
use chrono::Local;
use chrono::NaiveDate;
use chrono::NaiveDateTime;
use chrono::TimeZone;
use chrono::Timelike;

fn verify_against_date_command_local(path: &'static str, dt: NaiveDateTime) {
  let output = date_command(path)
    .arg("-d")
    .arg(date_argument(dt))
    .arg("+%Y-%m-%d %H:%M:%S %:z")
    .output()
    .unwrap();

  let date_command_str = String::from_utf8(output.stdout).unwrap();

  match Local.from_local_datetime(&dt) {
    chrono::MappedLocalTime::Ambiguous(a, b) => {
      // GNU date can select either offset during a fold.
      assert!(output.status.success(), "{dt}: {:?}", output.stderr);
      assert!(format!("{a}\n") == date_command_str || format!("{b}\n") == date_command_str)
    }
    chrono::MappedLocalTime::Single(a) => {
      assert!(output.status.success(), "{dt}: {:?}", output.stderr);
      assert_eq!(format!("{a}\n"), date_command_str);
    }
    chrono::MappedLocalTime::None => {
      assert_eq!(output.status.code(), Some(1), "expected GNU date to reject {dt}");
      assert_eq!("", date_command_str, "expected no reading in the gap at {dt}");
    }
  }
}

#[cfg(not(target_os = "aix"))]
const DATE_PATHS: &[&str] = &["/usr/bin/gnudate", "/usr/bin/date"];
#[cfg(target_os = "aix")]
const DATE_PATHS: &[&str] = &["/opt/freeware/bin/date"];

fn date_argument(dt: NaiveDateTime) -> String {
  format!(
    "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
    dt.year(),
    dt.month(),
    dt.day(),
    dt.hour(),
    dt.minute(),
    dt.second()
  )
}

fn date_command(path: &str) -> process::Command {
  let mut command = process::Command::new(path);
  command.env("LANG", "C").env("LC_ALL", "C");
  command
}

/// GNU date rejects nonexistent wall times. Other implementations can normalize them forward.
fn gnu_date() -> Option<&'static str> {
  let Some(program) = DATE_PATHS
    .iter()
    .copied()
    .find(|path| path::Path::new(path).try_exists().unwrap())
  else {
    eprintln!("No date command at {DATE_PATHS:?}, skipping");
    return None;
  };
  let version = date_command(program).arg("--version").output().unwrap();
  eprintln!("{program} --version: {version:?}");
  assert!(
    version.status.success() && String::from_utf8_lossy(&version.stdout).contains("GNU coreutils"),
    "expected GNU date at {program}"
  );
  Some(program)
}

#[test]
fn try_verify_against_date_command() {
  let Some(program) = gnu_date() else { return };

  thread::scope(|scope| {
    for year in [1975, 1976, 1977, 2020, 2021, 2022, 2073, 2074, 2075, 2076, 2077] {
      scope.spawn(move || {
        let january = |year| NaiveDate::from_ymd_opt(year, 1, 1).unwrap().and_hms_opt(0, 5, 1).unwrap();
        let mut date = january(year);
        let end = january(year + 1);
        while date <= end {
          verify_against_date_command_local(program, date);
          date += chrono::TimeDelta::try_hours(1).unwrap();
        }
      });
    }
  });
}

#[cfg(target_os = "linux")]
fn verify_against_date_command_format_local(path: &'static str, dt: NaiveDateTime) {
  let required_format = "d%d D%D F%F H%H I%I j%j k%k l%l m%m M%M q%q S%S T%T u%u U%U w%w W%W X%X y%y Y%Y z%:z";
  // a%a - depends from localization
  // A%A - depends from localization
  // b%b - depends from localization
  // B%B - depends from localization
  // h%h - depends from localization
  // c%c - depends from localization
  // p%p - depends from localization
  // r%r - depends from localization
  // x%x - fails, date is dd/mm/yyyy, chrono is dd/mm/yy, same as %D
  // Z%Z - too many ways to represent it, will most likely fail

  let output = date_command(path)
    .arg("-d")
    .arg(date_argument(dt))
    .arg(format!("+{required_format}"))
    .output()
    .unwrap();

  assert!(output.status.success(), "{dt}: {:?}", output.stderr);
  let date_command_str = String::from_utf8(output.stdout).unwrap();
  let ldt = Local.from_local_datetime(&dt).unwrap();
  let formatted_date = format!("{}\n", ldt.format(required_format));
  assert_eq!(date_command_str, formatted_date);
}

#[test]
#[cfg(target_os = "linux")]
fn try_verify_against_date_command_format() {
  let Some(program) = gnu_date() else { return };

  let mut date = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap().and_hms_opt(12, 11, 13).unwrap();
  while date.year() < 2008 {
    verify_against_date_command_format_local(program, date);
    date = date + Days::new(55);
  }
}
