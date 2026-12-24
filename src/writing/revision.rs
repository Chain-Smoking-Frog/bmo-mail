//! A draft's revision (`docs/api.md`, 「Writing」): a digest of each part a person reads before saying send, so
//! a send can name what changed since, with nothing kept in the store.

use std::fmt::{self, Display, Write};
use std::str::FromStr;

use ring::digest::{Context, SHA256};

use crate::http::Refused;
use crate::mail::{Draft, MailAddress};
use crate::writing::compose::ResolvedAttachment;

/// The parts compared, in the order a revision's pieces stand in.
const PARTS: [&str; 4] = ["recipients", "subject", "body", "attachments"];
/// How many bytes of each part's SHA-256 a revision keeps.
const KEPT: usize = 8;

/// The digests of a draft's recipients, subject, body with its pictures, and attachments, written as hex joined by `.`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DraftRevision([[u8; KEPT]; PARTS.len()]);

/// A digest over values each preceded by its length, so no two lists of values read alike.
struct Digest(Context);

impl Digest {
  fn new() -> Self {
    Self(Context::new(&SHA256))
  }

  fn count(&mut self, count: usize) {
    self.0.update(&(count as u64).to_be_bytes());
  }

  fn value(&mut self, value: &[u8]) {
    self.count(value.len());
    self.0.update(value);
  }

  fn people(&mut self, list: &[MailAddress]) {
    self.count(list.len());

    for one in list {
      self.value(one.name.as_bytes());
      self.value(one.address.as_bytes());
    }
  }

  fn finish(self) -> [u8; KEPT] {
    let mut kept = [0; KEPT];

    kept.copy_from_slice(&self.0.finish().as_ref()[..KEPT]);
    kept
  }
}

fn digest_of(value: &str) -> [u8; KEPT] {
  let mut digest = Digest::new();

  digest.value(value.as_bytes());
  digest.finish()
}

impl DraftRevision {
  /// The revision of a draft with its attachments as they are read now.
  pub fn of(draft: &Draft, attachments: &[ResolvedAttachment]) -> Self {
    let mut recipients = Digest::new();

    for list in [&draft.to, &draft.cc, &draft.bcc] {
      recipients.people(list);
    }

    let mut body = Digest::new();

    body.value(draft.html.as_bytes());
    body.count(draft.pictures.len());

    for picture in &draft.pictures {
      body.value(picture.kind.as_bytes());
      body.value(&picture.content);
    }

    let mut files = Digest::new();

    files.count(attachments.len());

    for file in attachments {
      files.value(file.filename.as_bytes());
      files.value(file.kind.as_bytes());
      files.value(&file.content);
    }

    Self([recipients.finish(), digest_of(&draft.subject), body.finish(), files.finish()])
  }

  /// The names of the parts that differ between the two.
  pub fn changed(&self, now: &Self) -> Vec<&'static str> {
    PARTS
      .into_iter()
      .zip(self.0.iter().zip(&now.0))
      .filter_map(|(part, (before, after))| (before != after).then_some(part))
      .collect()
  }

  /// Refuses a draft that is no longer what was read, naming the parts that changed.
  pub fn check(&self, now: &Self) -> Result<(), Refused> {
    let changed = self.changed(now);

    if changed.is_empty() {
      return Ok(());
    }

    Err(
      Refused::rule(
        "draft-changed",
        format!("the draft changed after it was read: {}", changed.join(", ")),
      )
      .next(
        "Read the draft again and show it to the person; change it or send it only once they say so again.",
      ),
    )
  }
}

impl Display for DraftRevision {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (index, part) in self.0.iter().enumerate() {
      if index > 0 {
        formatter.write_char('.')?;
      }

      for byte in part {
        write!(formatter, "{byte:02x}")?;
      }
    }

    Ok(())
  }
}

impl FromStr for DraftRevision {
  type Err = Refused;

  fn from_str(written: &str) -> Result<Self, Self::Err> {
    let unreadable = || Refused::bad_request("the revision is not one a read of a draft answers");
    let mut parts = [[0; KEPT]; PARTS.len()];
    let mut pieces = written.split('.');

    for part in &mut parts {
      let piece = pieces
        .next()
        .filter(|piece| piece.len() == KEPT * 2 && piece.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(unreadable)?;
      let number = u64::from_str_radix(piece, 16).map_err(|_| unreadable())?;

      *part = number.to_be_bytes();
    }

    match pieces.next() {
      None => Ok(Self(parts)),
      Some(_) => Err(unreadable()),
    }
  }
}
