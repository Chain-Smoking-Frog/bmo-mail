//! A stand-in for the account service's relations (bmo-web's `docs/accounts.md`, 「Relations」), which the
//! service asks who reaches what it keeps: tuples written and removed, checked as the deployment's `bmo_object`
//! rules check them. A person is checked as themselves and as every unit they stand in; `owner`, `member` and
//! `admin` hold as written, and `editor` for an owner or an admin besides.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use axum::routing::post;
use serde_json::{Value, json};
use tokio::net::TcpListener;

/// The token the stand-in is called with.
pub const TOKEN: &str = "account-token";

/// What the stand-in holds: the tuples written and the units each person stands in.
#[derive(Default)]
pub struct Held {
  tuples: BTreeSet<(String, String, String)>,
  units: HashMap<String, Vec<String>>,
}

pub type Relations = Arc<Mutex<Held>>;

impl Held {
  /// Writes a relation, as a unit or the console would.
  pub fn grant(&mut self, subject: &str, relation: &str, object: &str) {
    self.tuples.insert((subject.to_owned(), relation.to_owned(), object.to_owned()));
  }

  /// Takes a written relation away, as a deployment deleting the tuple would.
  pub fn revoke(&mut self, subject: &str, relation: &str, object: &str) {
    self.tuples.remove(&(subject.to_owned(), relation.to_owned(), object.to_owned()));
  }

  /// Places a person, `user:<id>`, in a unit, `unit:<id>`.
  pub fn place(&mut self, user: &str, unit: &str) {
    self.units.entry(user.to_owned()).or_default().push(unit.to_owned());
  }

  /// The subjects holding `relation` on `object`, as written.
  pub fn holders(&self, relation: &str, object: &str) -> Vec<String> {
    self
      .tuples
      .iter()
      .filter(|(_, held, on)| held == relation && on == object)
      .map(|(subject, _, _)| subject.clone())
      .collect()
  }

  /// Every relation written on an object, as `subject relation` pairs.
  pub fn on(&self, object: &str) -> Vec<(String, String)> {
    self
      .tuples
      .iter()
      .filter(|(_, _, on)| on == object)
      .map(|(subject, relation, _)| (subject.clone(), relation.clone()))
      .collect()
  }

  pub fn holds(&self, subject: &str, relation: &str, object: &str) -> bool {
    let mut subjects = vec![subject.to_owned()];

    subjects.extend(self.units.get(subject).cloned().unwrap_or_default());

    let written = |held: &str| {
      subjects
        .iter()
        .any(|one| self.tuples.contains(&(one.clone(), held.to_owned(), object.to_owned())))
    };

    match relation {
      "owner" | "member" | "admin" | "act_for" => written(relation),
      "editor" => written("editor") || written("owner") || written("admin"),
      "viewer" => written("viewer") || written("editor") || written("owner") || written("admin"),
      _ => false,
    }
  }
}

fn field(body: &Value, name: &str) -> String {
  body[name].as_str().unwrap_or_default().to_owned()
}

fn checked(held: &Held, body: &Value) -> bool {
  held.holds(&field(body, "subject"), &field(body, "relation"), &field(body, "object"))
}

async fn check(State(relations): State<Relations>, Json(body): Json<Value>) -> Json<Value> {
  Json(json!({ "allowed": checked(&relations.lock().unwrap(), &body) }))
}

async fn checks(State(relations): State<Relations>, Json(body): Json<Value>) -> Json<Value> {
  let held = relations.lock().unwrap();
  let allowed: Vec<bool> =
    body["checks"].as_array().into_iter().flatten().map(|one| checked(&held, one)).collect();

  Json(json!({ "allowed": allowed }))
}

async fn subjects(State(relations): State<Relations>, Json(body): Json<Value>) -> Json<Value> {
  let held = relations.lock().unwrap();

  Json(json!({ "subjects": held.holders(&field(&body, "relation"), &field(&body, "object")) }))
}

async fn write(State(relations): State<Relations>, Json(body): Json<Value>) -> Response {
  relations.lock().unwrap().grant(
    &field(&body, "subject"),
    &field(&body, "relation"),
    &field(&body, "object"),
  );

  StatusCode::NO_CONTENT.into_response()
}

async fn remove(State(relations): State<Relations>, Json(body): Json<Value>) -> Response {
  let tuple = (field(&body, "subject"), field(&body, "relation"), field(&body, "object"));

  relations.lock().unwrap().tuples.remove(&tuple);

  StatusCode::NO_CONTENT.into_response()
}

/// What `POST /callers/check` answers of a bearer that is no unit's key.
pub async fn no_unit() -> Json<Value> {
  Json(json!({ "caller": null, "holds": false }))
}

/// The stand-in's relation routes, to stand alone or beside another stand-in's.
pub fn routes(relations: Relations) -> Router {
  Router::new()
    .route("/relations/check", post(check))
    .route("/relations/checks", post(checks))
    .route("/relations/subjects", post(subjects))
    .route("/relations", axum::routing::put(write).delete(remove))
    .with_state(relations)
}

/// Serves a router on a port of its own and answers its address.
pub async fn serve(app: Router) -> String {
  let listener = TcpListener::bind("127.0.0.1:0").await.expect("the stand-in listens");
  let address = format!("http://{}", listener.local_addr().expect("the address is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  address
}

/// The relations stood in alone, and the settings naming them as the account service.
pub async fn stand_in() -> (Relations, Vec<(&'static str, String)>) {
  let relations = Relations::default();
  let address = serve(routes(Arc::clone(&relations)).route("/callers/check", post(no_unit))).await;

  (relations, keys(address))
}

/// The settings naming an account service at `address`.
pub fn keys(address: String) -> Vec<(&'static str, String)> {
  vec![
    ("BMO_MAIL_ACCOUNT_SERVICE__ADDRESS", address),
    ("BMO_MAIL_ACCOUNT_SERVICE__TOKEN", TOKEN.to_owned()),
  ]
}
