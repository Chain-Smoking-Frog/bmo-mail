//! The console face (`docs/api.md`, 「The console plugin bundle」): the manifest the service serves read through
//! bmo-ui's own reading in the release the client vendors, how far the console's credential and the service's
//! token reach, and a service serving no face without a credential or refusing to start on a broken build. What
//! the face answers and refuses of itself is bmo-chat's `bmo-console-face` crate's own tests'.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bmo_console_face::read_manifest;
use bmo_mail::events::About;
use bmo_mail::http::{Standing, router};
use bmo_mail::settings::Settings;
use bmo_mail::store::Store;
use bmo_mail::wording::Wording;
use serde_json::{Value, json};

use crate::relations::{keys, stand_in};

const TOKEN: &str = "test-token";
const CONSOLE: &str = "test-console-credential";
const OWNER: &str = "21";

/// Chooses the one crypto provider every TLS client of the service runs on, as the binary does at start.
fn provider() {
  let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
}

pub(crate) fn scratch(name: &str) -> PathBuf {
  provider();

  let folder = std::env::temp_dir().join(format!("bmo-mail-console-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The bmo-ui release the client vendors, the one packed file under `client/vendor/` named for bmo-ui.
fn vendored_release() -> PathBuf {
  let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("client").join("vendor");
  let mut releases: Vec<PathBuf> = std::fs::read_dir(&vendor)
    .expect("the vendor folder reads")
    .filter_map(|entry| entry.ok().map(|entry| entry.path()))
    .filter(|path| {
      path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("bmo-ui-"))
    })
    .collect();

  assert_eq!(releases.len(), 1, "one bmo-ui release stands vendored: {releases:?}");

  releases.remove(0)
}

/// The layer the vendored release names, as its bundle build writes it.
pub(crate) fn vendored_layer() -> String {
  let release = vendored_release();
  let name = release.file_name().and_then(|name| name.to_str()).expect("the release is named");

  name.trim_start_matches("bmo-ui-").trim_end_matches(".tgz").to_owned()
}

/// A bundle build in the folder's `console/`: a module, a stylesheet, words and the layer it was built on.
pub(crate) fn built(folder: &Path, layer: Option<&str>) {
  let console = folder.join("console");

  std::fs::create_dir_all(&console).expect("the console folder is made");
  std::fs::write(console.join("module.js"), "export default { routes: [] };\n")
    .expect("the module is written");
  std::fs::write(console.join("style.css"), ".mail-row{display:flex}").expect("the stylesheet is written");
  std::fs::write(console.join("words.json"), r#"{"ko":{"mail":{"title":{"screen":"Mail"}}}}"#)
    .expect("the words are written");

  if let Some(layer) = layer {
    std::fs::write(console.join("layer.json"), json!({ "layer": layer }).to_string())
      .expect("the layer is written");
  }
}

/// The routes of a service in `folder`, its settings naming the console's credential given, or what stops it.
async fn routes(folder: &Path, console: &str) -> Result<axum::Router, Vec<String>> {
  let (_relations, account_service) = stand_in().await;
  let mut environment = HashMap::from([
    ("BMO_MAIL_SERVER__TOKEN".to_owned(), TOKEN.to_owned()),
    ("BMO_MAIL_CONSOLE__TOKEN".to_owned(), console.to_owned()),
  ]);

  environment.extend(account_service.into_iter().map(|(key, value)| (key.to_owned(), value)));
  let settings = Settings::read(folder, Some(environment)).expect("the settings read");
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let wording = Wording::load(&settings).expect("the words load");

  router(Arc::new(Standing::new(settings, store, wording, None)))
}

/// A service in `folder`, answering on a port of its own.
async fn service(folder: &Path, console: &str) -> String {
  let app = routes(folder, console).await.expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the service listens");
  let address = format!("http://{}", listener.local_addr().expect("the address is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  address
}

/// A call with these headers: its status and its body.
async fn call(address: &str, path: &str, headers: &[(&str, &str)]) -> (u16, Vec<u8>) {
  let mut request = reqwest::Client::new().get(format!("{address}{path}"));

  for (name, value) in headers {
    request = request.header(*name, *value);
  }

  let answer = request.send().await.expect("the service answers");
  let status = answer.status().as_u16();

  (status, answer.bytes().await.expect("the body reads").to_vec())
}

#[tokio::test]
async fn the_served_manifest_reads_through_the_vendored_release() {
  let folder = scratch("manifest");
  let layer = vendored_layer();

  built(&folder, Some(&layer));

  let address = service(&folder, CONSOLE).await;
  let bearer = format!("Bearer {CONSOLE}");
  let (status, body) = call(&address, "/console-manifest", &[("authorization", &bearer)]).await;

  assert_eq!(status, 200);

  let manifest: Value = serde_json::from_slice(&body).expect("the manifest is JSON");
  let read = read_manifest(&manifest, &vendored_release()).expect("bmo-ui's release reads the manifest");

  assert_eq!(read["layer"], layer);
  assert_eq!(read["name"], "mail");
  assert_eq!(read["role"], "member");
  assert_eq!(read["pushKinds"], json!(["message.created"]));
  assert_eq!(read["pushPlaces"], json!({ "message.created": "/mail/{accountName}/inbox/{threadId}" }));
  assert_eq!(read["sidebarUnread"], json!({ "path": "/summary", "field": "unreadCount" }));
}

#[tokio::test]
async fn the_console_credential_reaches_the_screen_routes_alone() {
  let folder = scratch("credential");

  built(&folder, Some(&vendored_layer()));

  let address = service(&folder, CONSOLE).await;
  let console = format!("Bearer {CONSOLE}");
  let service_token = format!("Bearer {TOKEN}");

  // The console face holds a console call to the manifest's role, by bmo-ui's contract; the service asks nothing
  // of it.
  for bearer in [&console, &service_token] {
    let headers = [("authorization", bearer.as_str()), ("owner-key", OWNER), ("owner-role", "member")];
    let (status, body) = call(&address, "/accounts", &headers).await;

    assert_eq!(status, 200, "the accounts to {bearer}: {}", String::from_utf8_lossy(&body));
    assert_eq!(
      call(&address, "/accounts", &headers[..1]).await.0,
      403,
      "the accounts to {bearer} with no reader"
    );
  }

  assert_eq!(call(&address, "/health", &[("authorization", &console)]).await.0, 401);
  assert_eq!(call(&address, "/health", &[("authorization", &service_token)]).await.0, 200);
  assert_eq!(call(&address, "/console-manifest", &[("authorization", &service_token)]).await.0, 403);
}

/// The events a service holds, read as a page with these headers: the status and the kinds that came.
async fn paged(address: &str, headers: &[(&str, &str)]) -> (u16, Vec<String>) {
  let mut all = vec![("accept", "application/json")];

  all.extend_from_slice(headers);

  let (status, body) = call(address, "/events", &all).await;
  let page: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
  let kinds = page["items"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|event| event["kind"].as_str().map(str::to_owned))
    .collect();

  (status, kinds)
}

#[tokio::test]
async fn the_console_reads_the_whole_stream_only_by_the_platforms_relation() {
  let folder = scratch("stream");

  built(&folder, Some(&vendored_layer()));

  let (held, account_service) = stand_in().await;
  let mut environment = HashMap::from([
    ("BMO_MAIL_SERVER__TOKEN".to_owned(), TOKEN.to_owned()),
    ("BMO_MAIL_CONSOLE__TOKEN".to_owned(), CONSOLE.to_owned()),
  ]);

  environment.extend(account_service.into_iter().map(|(key, value)| (key.to_owned(), value)));

  let settings = Settings::read(&folder, Some(environment)).expect("the settings read");
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let wording = Wording::load(&settings).expect("the words load");
  let standing = Arc::new(Standing::new(settings, store, wording, None));
  let app = router(Arc::clone(&standing)).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the service listens");
  let address = format!("http://{}", listener.local_addr().expect("the address is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  standing
    .events
    .publish(
      "folder.changed",
      About {
        id: 1,
        owner: "7",
        name: "first",
      },
      &json!({}),
    )
    .await;

  let console = format!("Bearer {CONSOLE}");
  let service_token = format!("Bearer {TOKEN}");
  let read = |bearer: String, more: Vec<(&'static str, &'static str)>| {
    let address = address.clone();

    async move {
      let mut headers = vec![("authorization", bearer.as_str())];

      headers.extend(more);

      paged(&address, &headers).await
    }
  };

  // Before the relation is written, no unkeyed read passes, whatever role it claims.
  assert_eq!(read(console.clone(), vec![]).await.0, 403);
  assert_eq!(read(console.clone(), vec![("owner-role", "administrator")]).await.0, 403);

  standing.relations.settle(standing.store.pool()).await.expect("the relations settle");

  assert_eq!(
    held.lock().unwrap().holders("owner", "mail/stream:events"),
    vec!["system:root".to_owned()]
  );

  for bearer in [&console, &service_token] {
    assert_eq!(read(bearer.clone(), vec![]).await, (200, vec!["folder.changed".to_owned()]));
  }

  // A key is judged by its own person's relations alone, the platform's relation and any role claim
  // notwithstanding: a person reaching no account is refused, and one reaching an account reads its events only.
  standing
    .events
    .publish(
      "folder.changed",
      About {
        id: 2,
        owner: "8",
        name: "second",
      },
      &json!({}),
    )
    .await;

  assert_eq!(read(console.clone(), vec![("owner-key", OWNER)]).await.0, 403);
  assert_eq!(
    read(console.clone(), vec![("owner-key", OWNER), ("owner-role", "administrator")])
      .await
      .0,
    403
  );

  held.lock().unwrap().grant(&format!("user:{OWNER}"), "member", "mail/account:1");

  assert_eq!(
    read(console.clone(), vec![("owner-key", OWNER)]).await,
    (200, vec!["folder.changed".to_owned()])
  );
  assert_eq!(read(console.clone(), vec![]).await.1.len(), 2);

  held.lock().unwrap().revoke(&format!("user:{OWNER}"), "member", "mail/account:1");

  assert_eq!(read(console.clone(), vec![("owner-key", OWNER)]).await.0, 403);

  // The relation is the whole of the standing: deleting it ends the read, and a role claim brings none back.
  held.lock().unwrap().revoke("system:root", "owner", "mail/stream:events");

  assert_eq!(read(console.clone(), vec![("owner-role", "administrator")]).await.0, 403);
  assert_eq!(
    call(
      &address,
      "/events",
      &[("authorization", "Bearer wrong"), ("accept", "application/json")]
    )
    .await
    .0,
    403
  );
}

/// A service whose settings name this account service (none where `account_service` is empty), holding one event
/// of an account, answering on a port of its own.
async fn service_asking(name: &str, account_service: Vec<(&'static str, String)>) -> String {
  let folder = scratch(name);

  built(&folder, Some(&vendored_layer()));

  let mut environment = HashMap::from([
    ("BMO_MAIL_SERVER__TOKEN".to_owned(), TOKEN.to_owned()),
    ("BMO_MAIL_CONSOLE__TOKEN".to_owned(), CONSOLE.to_owned()),
  ]);

  environment.extend(account_service.into_iter().map(|(key, value)| (key.to_owned(), value)));

  let settings = Settings::read(&folder, Some(environment)).expect("the settings read");
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let wording = Wording::load(&settings).expect("the words load");
  let standing = Arc::new(Standing::new(settings, store, wording, None));
  let app = router(Arc::clone(&standing)).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the service listens");
  let address = format!("http://{}", listener.local_addr().expect("the address is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  standing
    .events
    .publish(
      "folder.changed",
      About {
        id: 1,
        owner: "7",
        name: "first",
      },
      &json!({}),
    )
    .await;

  address
}

#[tokio::test]
async fn the_stream_is_refused_403_where_the_account_service_is_not_named_or_does_not_answer() {
  let closed = std::net::TcpListener::bind("127.0.0.1:0").expect("a port is found");
  let dead = format!("http://{}", closed.local_addr().expect("the address is known"));

  drop(closed);

  let named_none = service_asking("stream-unnamed", Vec::new()).await;
  let silent = service_asking("stream-silent", keys(dead)).await;
  let console = format!("Bearer {CONSOLE}");
  let service_token = format!("Bearer {TOKEN}");

  for address in [&named_none, &silent] {
    for bearer in [&console, &service_token] {
      for more in [
        vec![],
        vec![("owner-key", OWNER)],
        vec![("owner-key", OWNER), ("owner-role", "administrator")],
      ] {
        let mut headers = vec![("accept", "application/json"), ("authorization", bearer.as_str())];

        headers.extend(more.clone());

        let (status, body) = call(address, "/events", &headers).await;
        let answer: Value = serde_json::from_slice(&body).expect("the refusal reads");

        assert_eq!(
          (status, answer["code"].as_str()),
          (403, Some("forbidden")),
          "{address} {more:?}: {answer}"
        );
      }
    }
  }
}

#[tokio::test]
async fn a_service_with_no_console_credential_serves_no_face() {
  let folder = scratch("no-credential");

  built(&folder, Some(&vendored_layer()));

  let address = service(&folder, "").await;

  assert_eq!(call(&address, "/console-manifest", &[("authorization", "Bearer ")]).await.0, 404);
  assert_eq!(
    call(&address, "/console-manifest", &[("authorization", &format!("Bearer {TOKEN}"))])
      .await
      .0,
    404
  );
}

#[tokio::test]
async fn a_build_the_face_refuses_stops_the_service() {
  let folder = scratch("no-layer");

  built(&folder, None);

  let faults = routes(&folder, CONSOLE).await.expect_err("the routes are refused");

  assert!(faults.iter().any(|fault| fault.contains("console face")), "{faults:?}");
}

#[test]
fn the_reach_names_the_address_and_both_credentials() {
  let environment = HashMap::from([
    ("BMO_MAIL_SERVER__LISTEN".to_owned(), "127.0.0.1:3971".to_owned()),
    ("BMO_MAIL_SERVER__TOKEN".to_owned(), TOKEN.to_owned()),
    ("BMO_MAIL_CONSOLE__TOKEN".to_owned(), CONSOLE.to_owned()),
  ]);
  let settings = Settings::read(&scratch("reach"), Some(environment)).expect("the settings read");

  assert_eq!(
    bmo_mail::console::reach(&settings),
    json!({ "address": "http://127.0.0.1:3971", "consoleToken": CONSOLE, "token": TOKEN })
  );
}
