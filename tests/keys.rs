//! A call under a unit's own key (`docs/api.md`, 「Who calls」): the account service's word on the key, the person it
//! acts for and what mail's own design (`relations.toml`) gives it, over a stand-in that answers
//! `POST /callers/check` from that design. The tokens are kept beside the keys, so the old way stands as it did.

use std::collections::HashMap;
use std::sync::Arc;

use bmo_mail::http::{Standing, router};
use bmo_mail::settings::Settings;
use bmo_mail::store::Store;
use bmo_mail::wording::Wording;
use reqwest::Method;
use serde_json::Value;

use crate::console::{built, vendored_layer};
use crate::relations::keys;
use crate::support::{
  KEY_AGENCY, KEY_OTHER, KEY_TESTBED, KEY_UNKNOWN, KEY_WEB, Stood, scratch, stand_accounts,
};

const TOKEN: &str = "test-token";
const CONSOLE: &str = "test-console-credential";
const OWNER: &str = "7";

struct Service {
  address: String,
  accounts: Stood,
}

/// The service over an account service holding mail's own declaration.
async fn served(name: &str) -> Service {
  let folder = scratch("console", name);
  let (accounts_address, accounts) = stand_accounts().await;

  built(&folder, Some(&vendored_layer()));
  accounts.take_design();

  let mut environment = HashMap::from([
    ("BMO_MAIL_SERVER__TOKEN".to_owned(), TOKEN.to_owned()),
    ("BMO_MAIL_CONSOLE__TOKEN".to_owned(), CONSOLE.to_owned()),
  ]);

  environment.extend(keys(accounts_address).into_iter().map(|(key, value)| (key.to_owned(), value)));

  let settings = Settings::read(&folder, Some(environment)).expect("the settings read");
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let wording = Wording::load(&settings).expect("the words load");
  let app = router(Arc::new(Standing::new(settings, store, wording, None))).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the service listens");
  let address = format!("http://{}", listener.local_addr().expect("the address is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  Service { address, accounts }
}

impl Service {
  /// A call with `bearer`, acting for `owner` where one is given: its status and its body.
  async fn ask(&self, method: Method, path: &str, bearer: &str, owner: Option<&str>) -> (u16, Value) {
    let mut request = reqwest::Client::new()
      .request(method, format!("{}{path}", self.address))
      .bearer_auth(bearer)
      .header("accept", "application/json")
      .header("owner-role", "member");

    if let Some(owner) = owner {
      request = request.header("owner-key", owner);
    }

    let answer = request.send().await.expect("the service answers");
    let status = answer.status().as_u16();
    let bytes = answer.bytes().await.expect("the body reads");

    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
  }

  async fn status(&self, method: Method, path: &str, bearer: &str, owner: Option<&str>) -> u16 {
    self.ask(method, path, bearer, owner).await.0
  }
}

#[tokio::test]
async fn the_console_and_the_tool_hosts_keys_act_for_the_person_they_name() {
  let service = served("keys-acting").await;

  for key in [KEY_WEB, KEY_AGENCY] {
    assert_eq!(service.status(Method::GET, "/accounts", key, Some(OWNER)).await, 200, "{key}");
    // A change passes the door and meets the route's own answer of an account that is none.
    assert_eq!(service.status(Method::DELETE, "/accounts/none", key, Some(OWNER)).await, 404, "{key}");
  }

  assert_eq!(service.status(Method::GET, "/accounts", TOKEN, Some(OWNER)).await, 200);
  assert_eq!(service.status(Method::GET, "/accounts", CONSOLE, Some(OWNER)).await, 200);
}

#[tokio::test]
async fn a_key_the_design_gives_nothing_reaches_no_route() {
  let service = served("keys-nothing").await;

  for key in [KEY_OTHER, KEY_UNKNOWN] {
    for (method, path, owner) in [
      (Method::GET, "/accounts", Some(OWNER)),
      (Method::GET, "/accounts", None),
      (Method::GET, "/health", None),
      (Method::GET, "/events", None),
      (Method::GET, "/owners/7/removal", Some(OWNER)),
      (Method::GET, "/outgoing-servers", None),
    ] {
      assert_eq!(service.status(method, path, key, owner).await, 403, "{key} {path}");
    }
  }
}

#[tokio::test]
async fn each_unit_reaches_its_own_routes_alone() {
  let service = served("keys-classes").await;

  assert_eq!(service.status(Method::GET, "/health", KEY_TESTBED, None).await, 200);
  assert_eq!(service.status(Method::GET, "/health", KEY_WEB, None).await, 403);
  assert_eq!(service.status(Method::GET, "/health", TOKEN, None).await, 200);
  // A token on a route that does not take it is no key.
  assert_eq!(service.status(Method::GET, "/health", CONSOLE, None).await, 401);

  assert_eq!(service.status(Method::GET, "/owners/7/removal", KEY_WEB, Some(OWNER)).await, 200);
  assert_eq!(service.status(Method::GET, "/owners/7/removal", KEY_AGENCY, Some(OWNER)).await, 403);

  assert!(![401, 403].contains(&service.status(Method::GET, "/outgoing-servers", KEY_WEB, None).await));
  assert_eq!(service.status(Method::GET, "/outgoing-servers", KEY_AGENCY, None).await, 403);

  assert_eq!(service.status(Method::GET, "/events", KEY_WEB, None).await, 200);
  assert_eq!(service.status(Method::GET, "/events", KEY_AGENCY, None).await, 403);
}

#[tokio::test]
async fn acting_for_a_person_opens_no_route_the_unit_holds_no_line_on() {
  let service = served("keys-own-line").await;

  service
    .accounts
    .relations
    .lock()
    .unwrap()
    .grant("service:other", "act_for", "mail/user:*");

  assert_eq!(service.status(Method::GET, "/accounts", KEY_OTHER, Some(OWNER)).await, 403);
  assert_eq!(service.status(Method::GET, "/events", KEY_OTHER, Some(OWNER)).await, 403);
}

#[tokio::test]
async fn a_key_naming_no_person_is_never_the_platform() {
  let service = served("keys-nobody").await;

  // The console's key holds the screens, and still needs the person the route is for.
  let (status, refused) = service.ask(Method::GET, "/accounts", KEY_WEB, None).await;
  assert_eq!((status, refused["code"].as_str()), (403, Some("forbidden")), "{refused}");
  assert_eq!(service.status(Method::GET, "/accounts", KEY_AGENCY, None).await, 403);
  // A key acts for an account alone.
  assert_eq!(service.status(Method::GET, "/accounts", KEY_WEB, Some("someone")).await, 403);
}

#[tokio::test]
async fn a_key_is_refused_where_the_account_service_answers_no_check() {
  let service = served("keys-unanswered").await;

  service.accounts.keys.lock().unwrap().callers_fail = true;

  let (status, refused) = service.ask(Method::GET, "/accounts", KEY_WEB, Some(OWNER)).await;
  assert_eq!((status, refused["code"].as_str()), (502, Some("upstream-failed")), "{refused}");
  assert_eq!(service.status(Method::GET, "/accounts", TOKEN, Some(OWNER)).await, 200);
}

#[tokio::test]
async fn the_consoles_key_reaches_the_face_and_no_other_units_does() {
  let service = served("keys-face").await;

  assert_eq!(service.status(Method::GET, "/console-manifest", KEY_WEB, None).await, 200);
  assert_eq!(service.status(Method::GET, "/console-manifest", KEY_AGENCY, None).await, 401);
  assert_eq!(service.status(Method::GET, "/console-manifest", CONSOLE, None).await, 200);
}
