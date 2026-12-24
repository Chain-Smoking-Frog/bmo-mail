//! The receiver, as the hosted tool asks it: the account a supervisor acts as, which is the account agency
//! registers as that supervisor's owner and never another's, and whose words the turn it is answering holds
//! (the receiver's `docs/api.md`, 「Supervisors」); and the node a person chose to read a service on, the same
//! choice a chat service reads its accounts by (the receiver's `docs/api.md`, 「The chat services」).

use receiver_client::ActingAccount;
use serde::Deserialize;

use super::{Failure, Reach};
use crate::client::segment;
use crate::settings::Upstream;

/// The unit's name in a sentence.
const NAME: &str = "the receiver";

/// A person's account on a service as the receiver answers it: the way it is read, and the node it is read on.
#[derive(Deserialize)]
struct SetAccount {
  mode: String,
  node: Option<String>,
}

/// The receiver's supervisor routes: the acting account, which the tool host's key asks, and a person's chosen
/// node, which the service's own does.
pub struct Receiver {
  acting: Reach,
  chat: Reach,
}

impl Receiver {
  pub fn new(upstream: &Upstream) -> Result<Self, Failure> {
    let reach = Reach::of(NAME, upstream)?;

    Ok(Self {
      acting: reach.clone(),
      chat: reach,
    })
  }

  /// The same, asked first under `host`'s key for the acting account and `own` for a chosen node.
  pub fn keyed(self, host: Option<String>, own: Option<String>) -> Self {
    Self {
      acting: self.acting.bearing(host),
      chat: self.chat.bearing(own),
    }
  }

  /// What `supervisor` is to act as: its own owner account, never another's, beside the reading of the turn it
  /// is answering, in `room` alone where one is named. Refused where the receiver knows no supervisor of that
  /// name, or where agency registers that supervisor under an organisation unit or no owner at all.
  pub async fn acting_for(&self, supervisor: &str, room: Option<i64>) -> Result<ActingAccount, Failure> {
    let room = room.map(|room| room.to_string());
    let mut query = vec![("supervisor", supervisor)];

    query.extend(room.as_deref().map(|room| ("room", room)));

    self.acting.get_queried("/acting-account", &query).await
  }

  /// The node `account` chose to read the service `via` on, as their messenger accounts are chosen; none where
  /// they chose none, which the receiver answers 404.
  pub async fn chosen_node(&self, account: &str, via: &str) -> Result<Option<String>, Failure> {
    let path = format!("/chat/accounts/{}", segment(account));

    match self.chat.get_queried::<SetAccount>(&path, &[("via", via)]).await {
      Ok(set) if set.mode == "node" => Ok(set.node.filter(|node| !node.is_empty())),
      Ok(_) => Ok(None),
      Err(Failure::Refused { status: 404, .. }) => Ok(None),
      Err(why) => Err(why),
    }
  }
}
