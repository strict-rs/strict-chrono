//! Attach the `defmt` table layout to the host fixture executable.

use std::io;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::Command;

fn main() -> io::Result<()> {
  // defmt.x supplies the format table. The fixture also needs GNU ld's normal
  // executable layout, including the program headers used by the Linux loader.
  let report = Command::new("ld.bfd").arg("--verbose").output()?;
  if !report.status.success() {
    return Err(io::Error::other(String::from_utf8_lossy(&report.stderr).into_owned()));
  }
  let report = String::from_utf8_lossy(&report.stdout);
  let marker = report
    .lines()
    .find(|line| !line.is_empty() && line.bytes().all(|byte| byte == b'='))
    .ok_or_else(|| io::Error::other("GNU ld did not report its default linker script"))?;
  let default_script = report
    .split_once(marker)
    .and_then(|(_, rest)| rest.split_once(marker))
    .map(|(body, _)| body)
    .ok_or_else(|| io::Error::other("GNU ld reported an incomplete default linker script"))?;
  let build_output = std::env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("Cargo did not set OUT_DIR"))?;
  let script = PathBuf::from(build_output).join("host.ld");
  std::fs::write(&script, default_script)?;

  let mut cargo = io::stdout().lock();
  writeln!(cargo, "cargo:rerun-if-changed=build.rs")?;
  writeln!(cargo, "cargo:rustc-link-arg-bin=chrono-defmt-tests=-fuse-ld=bfd")?;
  writeln!(cargo, "cargo:rustc-link-arg-bin=chrono-defmt-tests=-no-pie")?;
  writeln!(cargo, "cargo:rustc-link-arg-bin=chrono-defmt-tests=-T{}", script.display())?;
  writeln!(cargo, "cargo:rustc-link-arg-bin=chrono-defmt-tests=-Tdefmt.x")
}
