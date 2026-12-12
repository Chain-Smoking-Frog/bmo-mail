//! The service's console face (`docs/api.md`, 「The console plugin bundle」): its declaration and the bundle
//! build's folder, handed to bmo-chat's console face, which answers the manifest and the bundle's files and
//! guards them by bmo-ui's console plugin contract: the console's credential, or the key of the console the
//! account service answers for.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use bmo_console_face::{BundleFolder, Call, Console as ConsoleKey, ConsoleCredential, ConsoleFace};

use crate::callers::CONSOLE;
use crate::relations::{EDITOR, Relations};
use crate::settings::{Console, Settings};

/// Every manifest field the service decides.
pub const DECLARATION: &str = include_str!("console.json");

/// The files the bundle build writes into the console folder that the manifest names.
const MODULE_FILE: &str = "module.js";
const STYLESHEET_FILE: &str = "style.css";
const WORDS_FILE: &str = "words.json";

/// The console calling under a key of its own: the unit whose key holds `editor` on the console's standing.
struct KeyedConsole {
  relations: Relations,
  /// The service's own token, which is no unit's key and is never asked about.
  token: String,
}

#[async_trait]
impl ConsoleKey for KeyedConsole {
  async fn admits(&self, key: &str, _call: &Call<'_>) -> bool {
    key != self.token && self.relations.caller_holds(key, EDITOR, CONSOLE, None).await.unwrap_or(false)
  }
}

/// The console face the settings make: none where they name no console credential or the console folder holds
/// no build, and the face's refusal where the build or the declaration breaks the contract.
pub fn face(settings: &Settings, relations: &Relations) -> Result<Option<ConsoleFace>, String> {
  let console: &Console = &settings.console;

  if console.token.is_empty() || !console.dir.join(MODULE_FILE).is_file() {
    return Ok(None);
  }

  let keyed = KeyedConsole {
    relations: relations.clone(),
    token: settings.server.token.clone(),
  };
  let credential = ConsoleCredential::new(&console.token).with_console(Arc::new(keyed));

  ConsoleFace::new(DECLARATION, &folder(&console.dir), credential)
    .map(Some)
    .map_err(|why| format!("the console face is refused: {why}"))
}

/// The bundle build's folder, its stylesheet named where the build wrote one.
fn folder(dir: &Path) -> BundleFolder {
  let folder = BundleFolder::new(dir, MODULE_FILE, WORDS_FILE);

  if dir.join(STYLESHEET_FILE).is_file() {
    folder.with_stylesheet(STYLESHEET_FILE)
  } else {
    folder
  }
}

/// How a console reaches the service, as the testbed's console probe asks it: the base address, the console's
/// credential and the service's own token (`docs/api.md`, 「The command」).
pub fn reach(settings: &Settings) -> serde_json::Value {
  serde_json::json!({
    "address": format!("http://{}", settings.server.listen),
    "consoleToken": settings.console.token,
    "token": settings.server.token,
  })
}
