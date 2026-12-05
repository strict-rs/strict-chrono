//! Process-level contract of this repository's empty `x` registry.

#[cfg(test)]
mod tests {
  use std::io;
  use std::process::Command;
  use std::process::Output;

  use strict_test_support::PredicateFailure;
  use strict_test_support::ensure_that;

  /// The raw results before and after supplying the repository invocation signal.
  type DispatchAttempts = [io::Result<Output>; 2];

  #[test]
  fn empty_registry_dispatches_only_with_the_repository_invocation_signal() -> Result<(), Box<PredicateFailure<DispatchAttempts>>> {
    let attempts = [None, Some("1")].map(|signal| {
      let mut command = Command::new(env!("CARGO_BIN_EXE_stask"));
      let request = command.args(["--color", "never", "x"]).env_remove("CI");
      match signal {
        Some(value) => request.env("STASK_VIA_JUST", value),
        None => request.env_remove("STASK_VIA_JUST"),
      }
      .output()
    });
    ensure_that(
      attempts,
      "direct execution is rejected and guarded execution reaches the empty x registry",
      |results| {
        let [direct, admitted] = results.each_ref();
        direct.as_ref().is_ok_and(|output| {
          !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("direct `stask x` invocation is disabled")
        }) && admitted.as_ref().is_ok_and(|output| {
          let detail = "no repository-specific extension commands are registered";
          String::from_utf8_lossy(&output.stdout).contains(detail) || String::from_utf8_lossy(&output.stderr).contains(detail)
        })
      },
    )
    .map(drop)
    .map_err(Box::new)
  }
}
