//! Command-line exits and filesystem effects with and without a legacy format.

#![cfg(feature = "cli")]

use std::fs;
use std::process::Command;

use strict_test_support::ConditionFailure;
use strict_test_support::TempDir;
use strict_test_support::TestFailure;
use strict_test_support::ensure;

/// Assertion, fixture, and I/O failures from the CLI regression test.
#[derive(Debug, thiserror::Error)]
enum CliTestFailure {
  /// The observed command behavior did not match its contract.
  #[error(transparent)]
  Condition(#[from] ConditionFailure),
  /// Temporary fixture creation failed.
  #[error(transparent)]
  Fixture(#[from] TestFailure),
  /// A process or filesystem operation failed.
  #[error(transparent)]
  Io(#[from] std::io::Error),
}

#[cfg(any(
  feature = "legacy-16-le",
  feature = "legacy-16-be",
  feature = "legacy-32-le",
  feature = "legacy-32-be",
  feature = "legacy-64-le",
  feature = "legacy-64-be",
))]
#[test]
fn parser_exits_before_migration_for_help_and_incomplete_requests() -> Result<(), CliTestFailure> {
  let directory = TempDir::new("chrono-rkyv-migrate-parser")?;
  let input = directory.path().join("input.bin");
  fs::write(&input, b"original archive")?;
  let help = Command::new(env!("CARGO_BIN_EXE_chrono-rkyv-migrate"))
    .current_dir(directory.path())
    .args(["migrate", "--help"])
    .output()?;
  ensure(help.status.success(), "help must exit successfully")?;
  ensure(help.stderr.is_empty(), "help must use standard output")?;
  ensure(
    String::from_utf8_lossy(&help.stdout).contains("--input"),
    "help must describe the input option",
  )?;
  let invalid = Command::new(env!("CARGO_BIN_EXE_chrono-rkyv-migrate"))
    .current_dir(directory.path())
    .args(["migrate", "--input", "input.bin", "--in-place"])
    .output()?;
  ensure(invalid.status.code() == Some(1), "missing required options must fail")?;
  ensure(invalid.stdout.is_empty(), "invalid input must produce no payload")?;
  ensure(
    String::from_utf8_lossy(&invalid.stderr).contains("--type"),
    "the parser must name the missing type",
  )?;
  ensure(fs::read(&input)? == b"original archive", "parser exits must preserve the input")?;
  ensure(
    fs::read_dir(directory.path())?.count() == 1,
    "parser exits must create no other files",
  )?;
  Ok(())
}

#[cfg(not(any(
  feature = "legacy-16-le",
  feature = "legacy-16-be",
  feature = "legacy-32-le",
  feature = "legacy-32-be",
  feature = "legacy-64-le",
  feature = "legacy-64-be",
)))]
#[test]
fn missing_legacy_format_rejects_migration_without_changing_files() -> Result<(), CliTestFailure> {
  let directory = TempDir::new("chrono-rkyv-migrate-no-format")?;
  let input = directory.path().join("input.bin");
  let output = directory.path().join("output.bin");
  fs::write(&input, b"original archive")?;

  for destination in [vec!["--output", "output.bin"], vec!["--in-place"]] {
    let result = Command::new(env!("CARGO_BIN_EXE_chrono-rkyv-migrate"))
      .current_dir(directory.path())
      .args(["migrate", "--type", "month", "--source-version", "0.8", "--input", "input.bin"])
      .args(destination)
      .output()?;

    ensure(result.status.code() == Some(1), "unconfigured CLI reports failure")?;
    ensure(result.stdout.is_empty(), "unconfigured CLI emits no payload output")?;
    let diagnostic = String::from_utf8_lossy(&result.stderr);
    ensure(
      diagnostic.contains("no legacy archive format selected"),
      "diagnostic explains the missing build configuration",
    )?;
    for feature in [
      "legacy-16-le", "legacy-16-be", "legacy-32-le", "legacy-32-be", "legacy-64-le", "legacy-64-be",
    ] {
      ensure(diagnostic.contains(feature), "diagnostic names every supported format selector")?;
    }
    ensure(fs::read(&input)? == b"original archive", "unconfigured CLI preserves the input")?;
    ensure(!output.try_exists()?, "unconfigured CLI creates no output archive")?;
    ensure(
      fs::read_dir(directory.path())?.count() == 1,
      "unconfigured CLI creates no temporary files",
    )?;
  }
  Ok(())
}
