//! Agency, as the hosted tool asks it (`docs/mail.md`, 「A person's sent mail, read on their own machine」):
//! the node agency records as an account's own machine.

use serde::Deserialize;
use serde_json::Value;

use super::{Failure, Reach, account_id};
use crate::settings::Upstream;

/// The unit's name in a sentence.
const NAME: &str = "agency";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersonNodeRecord {
  owner_account: Value,
  node: String,
  #[serde(default)]
  own: bool,
}

#[derive(Deserialize)]
struct Items<T> {
  items: Vec<T>,
}

/// Agency's control routes the tool reads.
pub struct Agency(Reach);

impl Agency {
  pub fn new(upstream: &Upstream) -> Result<Self, Failure> {
    Reach::of(NAME, upstream).map(Self)
  }

  /// The same, asked first under the unit's `key`.
  pub fn keyed(self, key: Option<String>) -> Self {
    Self(self.0.bearing(key))
  }

  /// The node agency records as `account`'s own machine, its id compared as written out; none where it records
  /// none. The record marked `default`, where the account's runs are placed, plays no part.
  pub async fn own_node(&self, account: &str) -> Result<Option<String>, Failure> {
    let records: Items<PersonNodeRecord> = self.0.get("/person-nodes").await?;

    Ok(
      records
        .items
        .into_iter()
        .find(|record| record.own && account_id(&record.owner_account).as_deref() == Some(account))
        .map(|record| record.node),
    )
  }
}
