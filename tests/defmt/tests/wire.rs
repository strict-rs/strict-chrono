//! Run the host fixture and decode its raw output with its own linker table.

use std::error::Error;
use std::fs;
use std::io;

use defmt_decoder::DecodeError;
use defmt_decoder::Table;
use strict_standard::InputPolicy;
use strict_standard::ProcessOutput;
use strict_standard::ProcessRequest;
use strict_test_support::PredicateFailure;
use strict_test_support::TestFailure;
use strict_test_support::capture;
use strict_test_support::ensure_that;

/// All expected frames and the decoder's next observation after the expected end.
type Transcript = (ProcessOutput, [Result<String, DecodeError>; 8], Result<String, DecodeError>);

/// Host setup, ELF table, or wire-output contract failure.
#[derive(Debug, thiserror::Error)]
enum WireFailure {
  /// Could not read the ELF fixture.
  #[error("read the defmt fixture executable: {0}")]
  Executable(#[from] io::Error),
  /// Could not run or observe the ELF fixture.
  #[error(transparent)]
  Capture(#[from] TestFailure),
  /// The decoder rejected the executable's table.
  #[error("read the fixture's defmt table: {0}")]
  Table(#[source] Box<dyn Error + Send + Sync>),
  /// The fixture linked without its format table.
  #[error("the fixture ELF has no defmt table")]
  MissingTable,
  /// A process or frame outcome violated the contract.
  #[error(transparent)]
  Transcript(#[from] Box<PredicateFailure<Transcript>>),
}

#[test]
fn decodes_chronos_payloads_and_static_tags() -> Result<(), WireFailure> {
  let fixture = env!("CARGO_BIN_EXE_chrono-defmt-tests");
  let table = Table::parse(&fs::read(fixture)?)
    .map_err(|decoder_error| WireFailure::Table(decoder_error.into_boxed_dyn_error()))?
    .ok_or(WireFailure::MissingTable)?;
  let mut request = ProcessRequest::new(fixture, [""; 0]);
  request.stdin = InputPolicy::Closed;
  let output = capture(&request)?;
  let mut decoder = table.new_stream_decoder();
  decoder.received(&output.stdout);
  let mut message = || decoder.decode().map(|frame| frame.display_message().to_string());
  let expected = [
    "literal=OwnedLiteral { clock }",
    "space=OwnedSpace { \t  }",
    "directives=Numeric { Year, Zero }, Fixed { LongMonthName  }",
    "BCE=-0001-01-02",
    "expanded=+10000-03-04",
    "epoch=1970-01-01T00:00:00Z",
    "days=Days(18446744073709551615)",
    "errors=out of range, ParseError(TooLong)",
  ];
  let frames = expected.map(|_| message());
  let next = message();
  ensure_that(
    (output, frames, next),
    "the encoder preserves literal bytes, directive tags, calendar signs and widths, day counts and parse errors",
    |(process, messages, next)| {
      process.status.success()
        && messages
          .iter()
          .zip(expected)
          .all(|(decoded, expected)| decoded.as_deref() == Ok(expected))
        && *next == Err(DecodeError::UnexpectedEof)
    },
  )
  .map(drop)
  .map_err(|failure| WireFailure::from(Box::new(failure)))
}
