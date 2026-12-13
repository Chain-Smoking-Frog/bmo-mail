//! The account service as the tests of keys stand it in, beside the relations stand-in: the units' keys and what
//! each declared, answering `POST /callers/check` from the relations as the account service does.

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{post, put};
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

fn refused(status: StatusCode) -> Response {
  (status, Json(json!({ "code": "refused", "error": "refused" }))).into_response()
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

  if barred { refused(StatusCode::FORBIDDEN) } else { next.run(request).await }
}

async fn callers_check(State(stood): State<Stood>, Json(body): Json<Value>) -> Response {
  let field = |name: &str| body[name].as_str().unwrap_or_default();
  let namespace = {
    let keys = stood.keys.lock().unwrap();

    if keys.callers_fail {
      return refused(StatusCode::INTERNAL_SERVER_ERROR);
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
    return refused(StatusCode::from_u16(status).expect("a status"));
  }

  let key = headers.get("caller-key").and_then(|value| value.to_str().ok()).unwrap_or_default();
  let Some(namespace) = keys.keys.get(key).cloned() else {
    return refused(StatusCode::UNAUTHORIZED);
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
