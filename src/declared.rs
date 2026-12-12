//! What the unit's own design allows, declared to the account service (`relations.toml`, `docs/api.md`,
//! 「Who calls」): the unit calls under its own key once it starts, and the whole list replaces what it declared
//! before.

use std::sync::Arc;
use std::time::Duration;

use bmo_app_service::{Chain, Designed, identity_key, read_designed};

use crate::clients::Reach;
use crate::http::Standing;
use crate::settings::Settings;

/// The namespace the unit's objects and its key stand under.
pub const NAMESPACE: &str = "mail";

/// The unit's relations, as the file at the repository's root states them.
pub const RELATIONS: &str = include_str!("../relations.toml");

/// How long the account service has to answer one declaration.
const WAIT: Duration = Duration::from_secs(30);

/// The lines of the unit's own `relations.toml`.
pub fn lines() -> Result<Vec<Designed>, String> {
  read_designed(RELATIONS)
}

/// The unit's own key, where the settings' data root holds one.
pub fn own_key(settings: &Settings) -> Result<String, String> {
  unit_key(settings, NAMESPACE)
}

/// The key of the unit of `namespace`, where the settings' data root holds one.
pub fn unit_key(settings: &Settings, namespace: &str) -> Result<String, String> {
  if settings.server.data_root.as_os_str().is_empty() {
    return Err("the settings name no data root, so no unit has a key".to_owned());
  }

  identity_key(&settings.server.data_root, namespace)
}

/// The relations declared as soon as the account service answers, asked again after `pause` while it does not.
/// Where the settings name no account service nothing is asked; a missing key or a refusal is the error.
pub async fn declare(settings: &Settings, pause: Duration) -> Result<(), String> {
  if settings.account_service.address.is_empty() {
    return Ok(());
  }

  let key = own_key(settings)?;
  let account_service =
    Reach::of("the account service", &settings.account_service).map_err(|why| why.to_string())?;
  let token = account_service.token().map_err(|why| why.to_string())?;
  let chain =
    Chain::new(account_service.address(), &token, NAMESPACE, WAIT).with_road(bmo_app_transport::apply);

  chain.declare_when_answered(&key, &lines()?, pause).await.map_err(|why| why.to_string())
}

/// The declaration begun in the background: a failure is said once in the journal and the unit serves all the
/// same.
pub fn start(standing: Arc<Standing>, pause: Duration) {
  tokio::spawn(async move {
    if let Err(why) = declare(&standing.settings, pause).await {
      eprintln!("mail: the relations were not declared: {why}");
    }
  });
}
