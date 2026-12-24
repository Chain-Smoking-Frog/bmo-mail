//! What a send was agreed on (`docs/api.md`, 「Writing」): the draft a person read and the missing pictures they said
//! to send it without, held against the draft before the send waits and again as it goes.

use crate::http::Refused;
use crate::mail::Draft;
use crate::writing::drafts::missing_pictures;
use crate::writing::revision::DraftRevision;

/// What the person agreed to send.
#[derive(Clone, Debug, Default)]
pub struct Agreed {
  /// The draft as it was read; none sends it as it stands.
  pub revision: Option<DraftRevision>,
  /// The missing pictures it may go without, by the names the draft's answer gives them.
  pub missing_pictures: Vec<String>,
}

impl Agreed {
  /// Refuses a draft whose body shows a picture it does not hold, but for those agreed to.
  pub fn check_pictures(&self, draft: &Draft) -> Result<(), Refused> {
    let unagreed: Vec<String> = missing_pictures(draft)
      .into_iter()
      .filter(|name| !self.missing_pictures.contains(name))
      .collect();

    if unagreed.is_empty() {
      return Ok(());
    }

    Err(
      Refused::rule(
        "missing-pictures",
        format!("the body shows pictures the draft does not hold: {}", unagreed.join(", ")),
      )
      .next(
        "Read the draft again and tell the person which pictures are missing. Put them back or take them out of \
         the body, or, once the person says to send it without them, send it with their names in \
         acceptMissingPictures.",
      ),
    )
  }
}
