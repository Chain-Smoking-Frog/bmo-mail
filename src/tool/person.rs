//! Whose account a call of the hosted tool acts for (`docs/api.md`, 「The hosted tool」). One road, taken before
//! any entry touches a mailbox: the session record's holder, never an argument, asked of the receiver, which
//! answers the holder's own owner account and whose words the turn it is answering holds. Nothing of a person is
//! reached on a turn that is not their own, and a supervisor without an account of its own falls back to no
//! other account.

use crate::clients::Failure;
use crate::clients::receiver::Receiver;
use crate::declared;
use crate::settings::Settings;

/// The person one call acts for, as the receiver stated them.
pub struct Person {
  /// The mail owner key of their account: the id the receiver answered, never another's.
  pub account: String,
}

/// The person the session's holder `supervisor` acts for: the account agency registers as its owner, and never
/// another's. The turn is judged by the calling `room` alone, and by every round where it is unknown. Refused
/// with the English sentence the caller reads, before anything of a mailbox is touched.
pub async fn decide(settings: &Settings, supervisor: &str, room: Option<i64>) -> Result<Person, String> {
  if supervisor.trim().is_empty() {
    return Err("the session names no one holding it, so the call has no person to act for".to_owned());
  }

  let asked = |why| format!("the receiver could not be asked: {why}");
  let receiver = Receiver::new(&settings.receiver)
    .map_err(asked)?
    .keyed(declared::unit_key(settings, "agency").ok(), declared::own_key(settings).ok());
  let acting = receiver.acting_for(supervisor, room).await.map_err(|why| match why {
    Failure::Refused { .. } => format!("{supervisor} has no account of its own to act as: {why}"),
    other => asked(other),
  })?;

  match acting.personal_round {
    Some(true) => Ok(Person {
      account: acting.account.to_string(),
    }),
    Some(false) => Err(format!(
      "{supervisor} is answering a turn whose words are not all its own person's: a mail entry reads and \
       writes only for the person whose own words the turn answers"
    )),
    None => Err(format!(
      "the receiver said nothing of whose words {supervisor} is answering, so the turn cannot be judged: a \
       mail entry reads and writes only where every word of the turn is its own person's"
    )),
  }
}
