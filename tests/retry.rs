//! The service's and the hosted tool's own calls (`docs/api.md`, 「What the service reaches」): under a unit's key
//! first, and under the token used before once where the callee refuses the key, over a stand-in that records who
//! each call came as.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use bmo_mail::client::MailClient;
use bmo_mail::clients::account_service::{AccountService, Relation};
use bmo_mail::clients::agency::Agency;
use bmo_mail::clients::node::{NodeService, RunAsk};
use bmo_mail::clients::page_tokens::PageTokens;
use bmo_mail::clients::receiver::Receiver;
use bmo_mail::servers::organisation::Organisation;
use bmo_mail::settings::{Settings, Upstream};
use serde_json::json;

use crate::console::scratch;
use crate::relations::keys;
use crate::support::{KEY_AGENCY, KEY_OWN, keep_key};

const TOKEN: &str = "old-token";

/// Each call's path, its bearer and its `Caller-Key`.
type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

/// A stand-in taking the token, and a key only where `takes_keys`.
async fn callee(takes_keys: bool) -> (String, Seen) {
  let seen = Seen::default();
  let record = Arc::clone(&seen);
  let router = Router::new().fallback(move |uri: Uri, headers: HeaderMap| {
    let record = Arc::clone(&record);

    async move { answered(&record, uri.path(), &headers, takes_keys) }
  });

  (crate::relations::serve(router).await, seen)
}

fn answered(seen: &Seen, path: &str, headers: &HeaderMap, takes_keys: bool) -> Response {
  let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default();
  let bearer = header("authorization").trim_start_matches("Bearer ").to_owned();
  let key = header("caller-key").to_owned();
  let keyed = !key.is_empty() || (bearer != TOKEN && bearer != "account-token");

  seen.lock().expect("the record opens").push((path.to_owned(), bearer, key));

  if !takes_keys && keyed {
    return (StatusCode::UNAUTHORIZED, axum::Json(json!({ "code": "unauthorized", "error": "no" })))
      .into_response();
  }

  axum::Json(json!({
    "allowed": [true],
    "items": [],
    "account": 7,
    "administrator": false,
    "exitCode": 0,
    "stdout": "",
    "stderr": "",
    "token": "lent",
    "ready": true,
    "reason": null,
    "version": "0",
    "mode": "node",
    "node": "pc",
  }))
  .into_response()
}

fn upstream(address: &str) -> Upstream {
  Upstream {
    address: address.to_owned(),
    token: TOKEN.to_owned(),
    token_file: None,
  }
}

/// One call of every road that reaches a callee by a client of this crate.
async fn roads(address: &str) {
  let own = || Some(KEY_OWN.to_owned());
  let host = || Some(KEY_AGENCY.to_owned());
  let upstream = upstream(address);
  let relation = Relation {
    subject: "user:7".to_owned(),
    relation: "viewer",
    object: "mail/account:1".to_owned(),
  };

  let account_service = AccountService::new(&upstream).expect("the account service is named").keyed(own());
  assert_eq!(account_service.check(&[relation]).await.expect("the checks are answered"), [true]);

  let receiver = Receiver::new(&upstream).expect("the receiver is named").keyed(host(), own());
  assert_eq!(receiver.acting_for("u7").await.expect("the account is answered").account, 7);
  assert_eq!(
    receiver.chosen_node("7", "outlook").await.expect("the node is answered").as_deref(),
    Some("pc")
  );

  let agency = Agency::new(&upstream).expect("agency is named").keyed(own());
  assert_eq!(agency.own_node("7").await.expect("the records are answered"), None);

  let node = NodeService::new(&upstream).expect("the node service is named").keyed(own());
  let ask = RunAsk {
    account: "7",
    command: "true",
    shell: "sh",
    env: BTreeMap::new(),
  };
  assert_eq!(node.run("pc", &ask).await.expect("the run is answered").exit_code, Some(0));

  let tokens = PageTokens::new(&upstream).expect("the page tokens are named").keyed(own());
  assert_eq!(tokens.page_token("7", &["Mail.Read"]).await.expect("a token is lent").token, "lent");

  let mail = MailClient::new(address, TOKEN).with_key(host()).acting_for("7");
  assert!(mail.health().await.expect("the health is answered").ready);
}

fn came(seen: &Seen) -> Vec<(String, String, String)> {
  seen.lock().expect("the record opens").clone()
}

fn call(path: &str, bearer: &str, key: &str) -> (String, String, String) {
  (path.to_owned(), bearer.to_owned(), key.to_owned())
}

/// The calls as they come under the keys: the path, the bearer and the `Caller-Key`.
fn keyed() -> Vec<(String, String, String)> {
  vec![
    call("/relations/checks", TOKEN, KEY_OWN),
    call("/acting-account", KEY_AGENCY, ""),
    call("/chat/accounts/7", KEY_OWN, ""),
    call("/person-nodes", KEY_OWN, ""),
    call("/nodes/pc/runs", KEY_OWN, ""),
    call("/page-tokens", KEY_OWN, ""),
    call("/health", KEY_AGENCY, ""),
  ]
}

#[tokio::test]
async fn a_callee_that_takes_the_key_is_asked_once() {
  let (address, seen) = callee(true).await;

  roads(&address).await;

  assert_eq!(came(&seen), keyed());
}

#[tokio::test]
async fn a_callee_that_refuses_the_key_is_asked_again_under_the_token() {
  let (address, seen) = callee(false).await;

  roads(&address).await;

  let old: Vec<_> = keyed()
    .into_iter()
    .flat_map(|(path, bearer, key)| [call(&path, &bearer, &key), call(&path, TOKEN, "")])
    .collect();

  assert_eq!(came(&seen), old);
}

#[tokio::test]
async fn the_delegation_chain_is_asked_under_the_key_and_again_without_it() {
  for takes_keys in [true, false] {
    let (address, seen) = callee(takes_keys).await;
    let folder = scratch(&format!("retry-chain-{takes_keys}"));

    keep_key(&folder, KEY_OWN);

    let mut environment: HashMap<String, String> =
      keys(address).into_iter().map(|(key, value)| (key.to_owned(), value)).collect();

    environment.insert("BMO_MAIL_SERVER__DATA_ROOT".to_owned(), folder.join("data").display().to_string());

    let settings = Settings::read(&folder, Some(environment)).expect("the settings read");

    Organisation::new(&settings).declare().await;

    let came = came(&seen);
    let under_key = call("/chain/kinds/mail.servers", "account-token", KEY_OWN);
    let expected = if takes_keys {
      vec![under_key]
    } else {
      vec![under_key, call("/chain/kinds/mail.servers", "account-token", "")]
    };

    assert_eq!(came, expected);
  }
}
