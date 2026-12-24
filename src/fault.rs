//! Why the service's work on mail did not end in an answer (`docs/api.md`, 「Refusals」). A fault of the request
//! is refused under its status and code; anything else is the mail server not answering.

use std::fmt::{self, Display};

use axum::http::StatusCode;

use crate::http::{Refused, UPSTREAM_FAILED};

/// Why the work did not end in an answer.
#[derive(Debug)]
pub enum MailFault {
  /// The request asked for something wrong: refused under its own status and code.
  Refused(Refused),
  /// The mail server, or what stands behind it, failed: refused 502.
  Server(String),
}

impl MailFault {
  /// A failure of the mail server or the store, in its own words.
  pub fn server(why: impl Display) -> Self {
    Self::Server(why.to_string())
  }

  /// The code the fault is refused under.
  pub fn code(&self) -> &str {
    match self {
      Self::Refused(refused) => &refused.code,
      Self::Server(_) => UPSTREAM_FAILED,
    }
  }
}

/// The fault's own words, for a log line.
impl Display for MailFault {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Refused(refused) => formatter.write_str(&refused.error),
      Self::Server(why) => formatter.write_str(why),
    }
  }
}

impl From<Refused> for MailFault {
  fn from(refused: Refused) -> Self {
    Self::Refused(refused)
  }
}

impl From<sqlx::Error> for MailFault {
  fn from(why: sqlx::Error) -> Self {
    Self::server(why)
  }
}

impl From<MailFault> for Refused {
  fn from(fault: MailFault) -> Self {
    match fault {
      MailFault::Refused(refused) => refused,
      MailFault::Server(why) => {
        eprintln!("mail: the mail server did not answer: {why}");

        Refused::new(StatusCode::BAD_GATEWAY, UPSTREAM_FAILED, "the mail server did not answer")
      }
    }
  }
}
