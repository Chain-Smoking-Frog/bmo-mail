//! What the tests share: scratch folders, settings and small helpers, the receiver's acting-account answer, and
//! the account service as the tests of keys stand it in, beside the relations stand-in: the units' keys and what
//! each declared, answering `POST /callers/check` from the relations as the account service does.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{post, put};
use bmo_mail::client::ClientFailure;
use bmo_mail::settings::Settings;
use bmo_mail::wire::Fields;
use chrono::{DateTime, Utc};
use receiver_client::ActingAccount;
use serde_json::{Value, json};

use crate::relations::{self, Relations, serve};

pub const KEY_OWN: &str = "key-mail";
pub const KEY_WEB: &str = "key-web";
pub const KEY_AGENCY: &str = "key-agency";
pub const KEY_TESTBED: &str = "key-testbed";
/// A unit the account service knows and mail's design gives nothing.
pub const KEY_OTHER: &str = "key-other";
/// A key the account service does not know.
pub const KEY_UNKNOWN: &str = "key-unknown";

/// What the stand-in holds of keys and was asked.
#[derive(Default)]
pub struct Keys {
  /// The keys known, each the namespace of the unit it belongs to.
  pub keys: BTreeMap<String, String>,
  /// What units declared: each the namespace of the key it was made under, and how many lines.
  pub declared: Vec<(String, usize)>,
  /// The statuses the next declarations are answered with, in order, before one is taken.
  pub declare_answers: VecDeque<u16>,
  pub declare_calls: usize,
  /// Every request's method and path, and the `Caller-Key` it carried.
  pub seen: Vec<(String, Option<String>)>,
  /// Whether a request carrying `Caller-Key` is refused, as a service that does not take the key does.
  pub refuses_keys: bool,
  /// Whether every caller check fails.
  pub callers_fail: bool,
}

#[derive(Clone, Default)]
pub struct Stood {
  pub keys: Arc<Mutex<Keys>>,
  pub relations: Relations,
}

impl Stood {
  /// Lays mail's own declaration down as the account service holds it, as a start would have declared it.
  pub fn take_design(&self) {
    let mut relations = self.relations.lock().unwrap();

    for line in bmo_mail::declared::lines().expect("relations.toml reads") {
      relations.grant(&line.subject, &line.relation, &line.object);
    }
  }

  fn gives(&self, subject: &str, relation: &str, object: &str) -> bool {
    let kind = object.split_once(':').map(|(kind, _)| format!("{kind}:*")).unwrap_or_default();
    let relations = self.relations.lock().unwrap();

    relations.holds(subject, relation, object) || relations.holds(subject, relation, &kind)
  }
}

/// A scratch folder of its own under the area naming the test module, emptied where one stands, with the one
/// crypto provider every TLS client of the service runs on chosen, as the binary does at start.
pub fn scratch(area: &str, name: &str) -> PathBuf {
  let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
  let folder = std::env::temp_dir().join(format!("bmo-mail-{area}-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The settings of a service in `folder`: its token, and the given keys besides, as the environment sets them.
pub fn settings(folder: &Path, keys: &[(&str, String)]) -> Settings {
  let mut environment = HashMap::from([("BMO_MAIL_SERVER__TOKEN".to_owned(), "test-token".to_owned())]);

  environment.extend(keys.iter().map(|(key, value)| ((*key).to_owned(), value.clone())));

  Settings::read(folder, Some(environment)).expect("the settings read")
}

/// A port on this machine nothing listens on, so a sign-in there is refused at once.
pub fn closed_port() -> u16 {
  let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port is taken");

  listener.local_addr().expect("the port is known").port()
}

pub fn fields(pairs: &[(&str, &str)]) -> Fields {
  pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// The status and code a refused call of the client answered.
pub fn answered(failure: ClientFailure) -> (u16, String) {
  match failure {
    ClientFailure::Answered { status, answer, .. } => {
      (status, answer.map(|one| one.code).unwrap_or_default())
    }
    other => panic!("the call was not answered: {other}"),
  }
}

/// A stand-in's refusal.
pub fn refused(status: StatusCode, code: &str) -> Response {
  (status, Json(json!({ "code": code, "error": format!("{code} by the stand-in") }))).into_response()
}

pub fn bearer(headers: &HeaderMap) -> String {
  headers
    .get("authorization")
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .unwrap_or_default()
    .to_owned()
}

/// The receiver's acting-account answer: the account each supervisor acts as, what it says of the turn that
/// supervisor is answering, and the refusals of the ones standing for no account of their own. `record` is
/// handed the supervisor asked for and the token it was asked with.
pub fn acting_account(
  headers: &HeaderMap,
  query: &[(String, String)],
  token: &str,
  personal_round: Option<bool>,
  record: impl FnOnce(String, String),
) -> Response {
  if bearer(headers) != token {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }
  let supervisor = query
    .iter()
    .find(|(name, _)| name == "supervisor")
    .map(|(_, value)| value.clone())
    .unwrap_or_default();

  record(supervisor.clone(), bearer(headers));

  let account = match supervisor.as_str() {
    "u4" | "u60" | "u61" | "u62" => {
      supervisor.trim_start_matches('u').parse().expect("the name carries its account")
    }
    // The platform's own BMO: registered, but with no owner account of its own.
    "bmo" => return refused(StatusCode::CONFLICT, "no-owner-account"),
    // A supervisor agency files under an organisation unit instead of an account.
    "unit-12" => return refused(StatusCode::CONFLICT, "units-supervisor"),
    _ => return refused(StatusCode::NOT_FOUND, "unknown-supervisor"),
  };

  Json(ActingAccount {
    supervisor: Some(supervisor),
    account,
    administrator: false,
    personal_round,
    folders: None,
  })
  .into_response()
}

/// 09:30 on 2026-11-20 in Asia/Seoul, the settings' own zone.
pub fn morning() -> DateTime<Utc> {
  DateTime::from_timestamp_millis(1_795_134_600_000).expect("the moment reads")
}

/// The sentence of a tool call's refusal.
pub fn refusal_text(result: &Value) -> String {
  assert_eq!(result["isError"], json!(true), "a refusal: {result}");

  result["content"][0]["text"].as_str().expect("the refusal says why").to_owned()
}

async fn recorded(State(stood): State<Stood>, request: Request, next: Next) -> Response {
  let key = request
    .headers()
    .get("caller-key")
    .and_then(|value| value.to_str().ok())
    .map(str::to_owned);
  let line = format!("{} {}", request.method(), request.uri().path());
  let barred = {
    let mut keys = stood.keys.lock().unwrap();

    keys.seen.push((line, key.clone()));
    key.is_some() && keys.refuses_keys
  };

  if barred { refused(StatusCode::FORBIDDEN, "refused") } else { next.run(request).await }
}

async fn callers_check(State(stood): State<Stood>, Json(body): Json<Value>) -> Response {
  let field = |name: &str| body[name].as_str().unwrap_or_default();
  let namespace = {
    let keys = stood.keys.lock().unwrap();

    if keys.callers_fail {
      return refused(StatusCode::INTERNAL_SERVER_ERROR, "refused");
    }

    keys.keys.get(field("key")).cloned()
  };
  let (relation, object) = (field("relation"), field("object"));
  let held = namespace.as_ref().is_some_and(|namespace| {
    let unit = format!("service:{namespace}");
    let own = object.split_once('/').map_or("", |(own, _)| own);

    // As the account service answers: with a person, the unit's own line on the object is not read.
    match body["for"].as_str() {
      None => stood.gives(&unit, relation, object),
      Some(person) => {
        stood.gives(&unit, "act_for", &format!("{own}/user:*"))
          && (stood.gives(person, relation, object) || stood.gives("user:*", relation, object))
      }
    }
  });

  Json(json!({ "caller": namespace, "holds": held })).into_response()
}

async fn declared(
  State(stood): State<Stood>,
  headers: axum::http::HeaderMap,
  Json(body): Json<Value>,
) -> Response {
  let mut keys = stood.keys.lock().unwrap();

  keys.declare_calls += 1;

  if let Some(status) = keys.declare_answers.pop_front() {
    return refused(StatusCode::from_u16(status).expect("a status"), "refused");
  }

  let key = headers.get("caller-key").and_then(|value| value.to_str().ok()).unwrap_or_default();
  let Some(namespace) = keys.keys.get(key).cloned() else {
    return refused(StatusCode::UNAUTHORIZED, "refused");
  };
  let lines = body["relations"].as_array().map_or(0, Vec::len);

  keys.declared.push((namespace, lines));

  StatusCode::OK.into_response()
}

/// The stand-in, knowing the tests' keys, beside the relations stand-in; its address and what it holds.
pub async fn stand_accounts() -> (String, Stood) {
  let stood = Stood::default();

  stood.keys.lock().unwrap().keys = [
    (KEY_OWN, "mail"),
    (KEY_WEB, "web"),
    (KEY_AGENCY, "agency"),
    (KEY_TESTBED, "testbed"),
    (KEY_OTHER, "other"),
  ]
  .into_iter()
  .map(|(key, unit)| (key.to_owned(), unit.to_owned()))
  .collect();

  let app = Router::new()
    .route("/relations/designed", put(declared))
    .route("/callers/check", post(callers_check))
    .with_state(stood.clone())
    .merge(relations::routes(Arc::clone(&stood.relations)))
    .layer(middleware::from_fn_with_state(stood.clone(), recorded));

  (serve(app).await, stood)
}

/// Mail's own key, kept in `folder`'s data root as the deployment's identity step leaves it.
pub fn keep_key(folder: &Path, key: &str) {
  let identity = folder.join("data/env/identity");

  std::fs::create_dir_all(&identity).expect("the identity folder is made");
  std::fs::write(identity.join("mail.token"), format!("{key}\n")).expect("the key is written");
}
