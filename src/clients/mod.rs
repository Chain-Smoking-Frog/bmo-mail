//! The clients of the units the service and its hosted tool call (`docs/api.md`, 「What the service reaches」,
//! 「The hosted tool」), one module for each,
//! holding only the calls this repository makes, and what every one of them stands on: a unit reached at its
//! address with the token its file holds.

pub mod account_service;
pub mod agency;
pub mod node;
pub mod page_tokens;
pub mod receiver;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;

use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::settings::Upstream;
use crate::wire::WireError;

/// Why a call of a unit came to no answer of the shape it asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
  /// The settings name no address or no token file for the unit, or the file does not read.
  Unconfigured(String),
  /// The unit answered with a status that is no success: its code and sentence where its body was the common
  /// error shape.
  Refused {
    unit: &'static str,
    status: u16,
    answer: Option<WireError>,
  },
  /// Nothing answered at the address.
  Unreached(String),
  /// A success came back in no shape the call reads.
  Unreadable(String),
}

impl std::fmt::Display for Failure {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Unconfigured(why) | Self::Unreached(why) | Self::Unreadable(why) => out.write_str(why),
      Self::Refused {
        unit,
        status,
        answer: Some(answer),
      } => write!(out, "{unit} answered {status} {}: {}", answer.code, answer.error),
      Self::Refused {
        unit,
        status,
        answer: None,
      } => write!(out, "{unit} answered {status}"),
    }
  }
}

/// Where a unit's token is had: given itself, or read from its file at each call.
#[derive(Clone)]
enum Token {
  Given(String),
  File(PathBuf),
}

/// The client of one unit's address, on the road the base gives it: the unit's socket beside its port
/// where one answers on this machine, its address everywhere else.
pub fn client(address: &str) -> Client {
  bmo_app_transport::apply(Client::builder(), address).build().unwrap_or_default()
}

/// Whether a callee refused who asked: the answer after which the old way is tried once.
pub fn refused(status: StatusCode) -> bool {
  matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

/// Says once for each callee that it refused a unit's key.
pub fn said_retry(peer: &'static str) {
  static SAID: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());

  if SAID.lock().is_ok_and(|mut said| said.insert(peer)) {
    eprintln!("mail: {peer} refused the unit's key; asked under the token");
  }
}

/// A request sent under `key` where one is held, and under `token` where none is or `peer` refuses the key.
pub async fn under_key(
  peer: &'static str,
  request: RequestBuilder,
  key: Option<&str>,
  token: &str,
) -> reqwest::Result<Response> {
  if let Some(key) = key
    && let Some(again) = request.try_clone()
  {
    let answer = request.bearer_auth(key).send().await?;

    if !refused(answer.status()) {
      return Ok(answer);
    }

    said_retry(peer);
    return again.bearer_auth(token).send().await;
  }

  request.bearer_auth(token).send().await
}

/// A unit's key as a callee takes it.
#[derive(Clone)]
enum Key {
  /// The bearer, in the token's place.
  Bearer(String),
  /// `Caller-Key` beside the token, as the account service takes it.
  Named(String),
}

/// A unit reached at its address with its token.
#[derive(Clone)]
pub struct Reach {
  name: &'static str,
  address: String,
  token: Token,
  key: Option<Key>,
  http: Client,
}

impl Reach {
  /// The unit `name` as `upstream` names it, asked over the road its address gives; refused where the
  /// settings leave its address or its token out.
  pub fn of(name: &'static str, upstream: &Upstream) -> Result<Self, Failure> {
    let address = upstream.address.trim_end_matches('/');
    let token = match (upstream.token.trim(), &upstream.token_file) {
      ("", Some(file)) => Some(Token::File(file.clone())),
      ("", None) => None,
      (given, _) => Some(Token::Given(given.to_owned())),
    };

    match token {
      Some(token) if !address.is_empty() => Ok(Self {
        http: client(address),
        name,
        address: address.to_owned(),
        token,
        key: None,
      }),
      _ => Err(Failure::Unconfigured(format!("the settings name no address and token for {name}"))),
    }
  }

  /// The same, asked first with `key` as the bearer.
  pub fn bearing(mut self, key: Option<String>) -> Self {
    self.key = key.map(Key::Bearer);
    self
  }

  /// The same, naming the asking unit by `key` beside the token.
  pub fn naming(mut self, key: Option<String>) -> Self {
    self.key = key.map(Key::Named);
    self
  }

  /// The unit's address, without a trailing slash.
  pub fn address(&self) -> &str {
    &self.address
  }

  /// The token as it stands now, a file's surrounding whitespace dropped. The sentence names the file, never
  /// what it holds.
  pub fn token(&self) -> Result<String, Failure> {
    let file = match &self.token {
      Token::Given(token) => return Ok(token.clone()),
      Token::File(file) => file,
    };
    let unread =
      |why: String| Failure::Unconfigured(format!("the token file for {} does not read: {why}", self.name));
    let token = std::fs::read_to_string(file).map_err(|why| unread(why.to_string()))?;
    let token = token.trim();

    if token.is_empty() {
      Err(unread("it is empty".to_owned()))
    } else {
      Ok(token.to_owned())
    }
  }

  fn request(&self, method: Method, path: &str) -> RequestBuilder {
    self.http.request(method, format!("{}{path}", self.address))
  }

  /// `GET path`, read as `T`.
  pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Failure> {
    self.send(self.request(Method::GET, path)).await
  }

  /// `GET path` with the query pairs `query`, each name and value encoded by the request's own writer, read
  /// as `T`.
  pub async fn get_queried<T: DeserializeOwned>(
    &self,
    path: &str,
    query: &[(&str, &str)],
  ) -> Result<T, Failure> {
    self.send(self.request(Method::GET, path).query(query)).await
  }

  /// `PUT path` with `body`, read as `T`.
  pub async fn put<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, Failure> {
    self.send(self.request(Method::PUT, path).json(body)).await
  }

  /// `POST path` with `body`, read as `T`.
  pub async fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, Failure> {
    self.send(self.request(Method::POST, path).json(body)).await
  }

  /// `DELETE path` with `body`, read as `T`.
  pub async fn delete<B: Serialize, T: DeserializeOwned>(
    &self,
    path: &str,
    body: &B,
  ) -> Result<T, Failure> {
    self.send(self.request(Method::DELETE, path).json(body)).await
  }

  /// A request under the token beside `Caller-Key`, made once more without the key where the unit refuses it.
  async fn named(&self, request: RequestBuilder, key: &str, token: &str) -> reqwest::Result<Response> {
    let request = request.bearer_auth(token);
    let again = request.try_clone();
    let answer = request.header("caller-key", key).send().await?;

    match again {
      Some(again) if refused(answer.status()) => {
        said_retry(self.name);
        again.send().await
      }
      _ => Ok(answer),
    }
  }

  async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, Failure> {
    let token = self.token()?;
    let answer = match &self.key {
      Some(Key::Named(key)) => self.named(request, key, &token).await,
      Some(Key::Bearer(key)) => under_key(self.name, request, Some(key), &token).await,
      None => under_key(self.name, request, None, &token).await,
    }
    .map_err(|why| Failure::Unreached(format!("{} could not be reached: {why}", self.name)))?;
    let status = answer.status();
    let body = answer
      .bytes()
      .await
      .map_err(|why| Failure::Unreached(format!("{}'s answer broke off: {why}", self.name)))?;

    if !status.is_success() {
      return Err(Failure::Refused {
        unit: self.name,
        status: status.as_u16(),
        answer: serde_json::from_slice(&body).ok(),
      });
    }

    // An answer with no body, a 204 among them, reads as JSON's null.
    let body: &[u8] = if body.is_empty() { b"null" } else { &body };

    serde_json::from_slice(body)
      .map_err(|why| Failure::Unreadable(format!("{}'s answer does not read: {why}", self.name)))
  }
}

/// An account's id written out, as a unit writes it either as a number or as a string; none for anything else.
pub fn account_id(value: &Value) -> Option<String> {
  match value {
    Value::Number(number) => Some(number.to_string()),
    Value::String(text) if !text.is_empty() => Some(text.clone()),
    _ => None,
  }
}
