//! The hosted tool's reading entries (`docs/api.md`, 「The hosted tool」), called as the tool host calls it.
//!
//! Whose account a call acts for is the standing rule under every one of them: the session record's holder,
//! asked of the receiver for its own account and for whose words the turn it is answering holds. These tests hold
//! every entry to that one road, and to refusing before anything of a mailbox is touched where the turn is not
//! that person's own, where the receiver says nothing of the turn, and where the holder stands for no account; the
//! one entry reading a path of this machine is held to answering only for a person the account service answers
//! holds `editor` on the machine's files. Two people stand in a scratch store behind the service's own routes, so an entry is seen to answer
//! its own person alone and to name nothing of the other's, and a third holds no mail account at all. No mail
//! is sent and no mail server of anyone's is reached.
//!
//! The manifest, the schemas and the entries the executable answers are held to one another here too, so an
//! entry registered, declared or written down alone is a failing test.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use bmo_mail::tool::{answer, entries, full_name, held};
use serde_json::{Value, json};

use crate::accounts::{keep_account, service};
use crate::relations::{Relations, stand_in};
use crate::support::{acting_account, morning, refusal_text, refused, scratch};

const TOKEN: &str = "test-token";
const RECEIVER_TOKEN: &str = "receiver-test-token";
const ACCOUNT_TOKEN: &str = crate::relations::TOKEN;

/// The two people of the scratch store, by the account their supervisors act as.
const FIRST: &str = "60";
const SECOND: &str = "61";
/// The person who holds no mail account of their own, named by the supervisor standing for them.
const NO_MAIL: &str = "u62";

/// 09:30 on 2026-11-20 in Asia/Seoul, the settings' own zone: the moment a day left out is read from, and the
/// `at` of every message these stand-ins answer.
const MORNING: i64 = 1_795_134_600_000;

/// The entries that change nothing, which the host reaches by `call`. Every other entry of this tool writes,
/// and its manifest says so by carrying no `read_only` hint.
const READING: [&str; 9] = [
  "mail_draft_read",
  "mail_send_read",
  "mail_accounts",
  "mail_folders",
  "mail_labels",
  "mail_messages",
  "mail_message",
  "mail_thread",
  "mail_sent",
];

/// The bodies a message read whole holds here: a text, a text and its HTML together, and HTML alone.
const TEXT: &str = "the plan for the week";
const HTML: &str = "<p>the plan for the week</p>";
const ONLY_HTML: &str = "<p>the plan, holding no text</p>";

/// The revision a read of a draft answers here.
const REVISION: &str = "0000000000000001.0000000000000002.0000000000000003.0000000000000004";

/// Why a draft lacking a picture is not sent, in the service's own words.
const LACKING: &str = "the body shows pictures the draft does not hold: lost@example.com";

/// The file `mail_draft_attach` attaches: a path on the machine the call runs on, and what stands there.
const ATTACHED: &str = "attached.txt";
const ATTACHED_BYTES: &[u8] = b"the file attached to the draft";

/// What the account service holds of the acting person on the machine's files, `mail/machine:files`: `editor`
/// is the one relation a path of this machine is read or written under.
#[derive(Clone, Copy)]
enum Paths {
  /// The person holds `editor` on the machine's files, so a path of this machine stands open to them.
  Open,
  /// Nothing written: no path of this machine.
  Closed,
  /// Only `member`, which reaches no path of this machine.
  Member,
}

impl Paths {
  /// The relation written for the person on the machine's files, where one is.
  fn relation(self) -> Option<&'static str> {
    match self {
      Self::Open => Some("editor"),
      Self::Closed => None,
      Self::Member => Some("member"),
    }
  }
}

/// What the receiver answers as `personalRound`, where it answers it at all.
#[derive(Clone, Copy)]
enum Turn {
  /// Every word of the turn is the acting person's own.
  Own,
  /// The turn holds another's words beside them.
  Mixed,
  /// The receiver says nothing of the turn, which stands for no turn of one person's.
  Unasked,
}

/// One call the stand-in mail service saw.
#[derive(Debug, Clone)]
struct Reached {
  /// Its method, path and query as one line.
  line: String,
  /// The owner key it carried.
  owner: String,
  /// The body it carried, empty where it carried none.
  body: String,
}

/// What the stand-ins were asked, in the order they were asked.
#[derive(Debug, Default)]
struct Asked {
  /// Each supervisor name the receiver was asked to act as, with the token it was asked with.
  acting: Vec<(String, String)>,
  /// The room named in each question to the receiver, none where it named none.
  rooms: Vec<Option<String>>,
  /// Each call the stand-in mail service saw.
  service: Vec<Reached>,
}

type Shared = Arc<Mutex<Asked>>;

/// The mail service as the entries reach it: whose key a call carried, what it sent, and what the owner behind
/// it holds. A reading answers what that owner holds; a writing call answers the thing as it now stands, bodies
/// and all, exactly as the route answers it to every caller.
async fn mailboxes(State(asked): State<Shared>, request: Request) -> Response {
  let uri = request.uri().clone();
  let path = uri.path().to_owned();
  let method = request.method().to_string();
  let owner = header(&request, "owner-key");
  let line = format!("{} {path}{}", method, uri.query().map_or(String::new(), |query| format!("?{query}")));
  let sent = axum::body::to_bytes(request.into_body(), BODY_BOUND)
    .await
    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    .unwrap_or_default();

  asked.lock().expect("the record opens").service.push(Reached {
    line,
    owner: owner.clone(),
    body: sent.clone(),
  });

  // A name holding nothing, and a name standing under another owner: the answers the routes themselves give.
  if path.contains("/gone") {
    return refused(StatusCode::NOT_FOUND, "not-found");
  }
  if path.contains("not-yours") {
    return (
      StatusCode::FORBIDDEN,
      axum::Json(json!({
        "code": "forbidden", "error": "the account stands under another owner",
        "whoMay": "the account's owner", "next": "ask the owner to add the account",
      })),
    )
      .into_response();
  }

  let named = format!("box-{owner}");
  let sent_into: Value = serde_json::from_str(&sent).unwrap_or_else(|_| json!({}));

  // Every writing route answers the thing it changed, so the stand-in answers it the way the service does.
  match method.as_str() {
    "PATCH" if path.contains("/messages/") => return changed(&named, &path, &sent_into),
    "POST" if path.ends_with("/drafts") => return started(&named, &sent_into),
    "PATCH" if path.contains("/drafts/") => return rewritten(&named, &path, &sent_into),
    "POST" if path.ends_with("/attachments") => return attached(&named, &sent_into),
    "POST" if path.ends_with("/sends") => return queued(&named, &sent_into),
    "DELETE" if path.contains("/sends/") => return taken_back(&path),
    _ => {}
  }

  let body = if path.ends_with("/folders") {
    json!({ "items": [folder(&named)], "more": false })
  } else if path.ends_with("/labels") {
    json!({ "items": [label()], "more": false })
  } else if path.ends_with("/messages") {
    json!({ "items": [message(&named, "m1", true)], "more": true })
  } else if path.contains("/threads/") {
    json!({ "id": "t1", "accountName": named, "subject": "Weekly plan", "messages": [
      holding(&named, "m1", Some(TEXT), Some(HTML)),
      holding(&named, "m2", None, Some(ONLY_HTML)),
    ] })
  } else if let Some(id) = path.split("/drafts/").nth(1) {
    let mut read = draft(&named, id, "new", json!([]), "Weekly plan", json!([]));

    read["revision"] = json!(REVISION);
    read["pictures"] = json!([
      { "contentId": "picture.1", "name": "image1.png", "mediaType": "image/png", "size": 2_048, "content": null },
      { "contentId": null, "name": "image2.gif", "mediaType": "image/gif", "size": 43, "content": null },
    ]);
    read
  } else if let Some(id) = path.split("/sends/").nth(1) {
    let failure = match id {
      "stopped" => Some(("draft-changed", "the draft changed after it was read: body")),
      "lacking" => Some(("missing-pictures", LACKING)),
      "unanswered" => Some(("upstream-failed", "the connection was closed")),
      _ => None,
    };

    json!({
      "id": id, "accountName": named, "draftId": "d1",
      "state": if failure.is_some() { "failed" } else { "sent" },
      "sendAt": MORNING,
      "failure": failure.map(|(_, why)| why),
      "failureCode": failure.map(|(code, _)| code),
    })
  } else if let Some(id) = path.split("/messages/").nth(1) {
    // A message read whole, holding the bodies its id says it holds.
    json!(match id {
      "both" => holding(&named, id, Some(TEXT), Some(HTML)),
      "html" => holding(&named, id, None, Some(HTML)),
      _ => holding(&named, id, Some(TEXT), None),
    })
  } else {
    json!({ "items": [account(&named)], "more": false })
  };

  axum::Json(body).into_response()
}

/// The most bytes a stand-in reads of one call: past the largest file an entry carries.
const BODY_BOUND: usize = 16 * 1024 * 1024;

/// `PATCH /accounts/{accountName}/messages/{messageId}`: the message as it now stands, its flags, labels and
/// folder moved as the change named them and its bodies still on it, as the route answers a message read whole.
/// A change of the message `silent` is answered with nothing, as a server that says nothing of where a moved
/// message landed answers it.
fn changed(named: &str, path: &str, patch: &Value) -> Response {
  let id = path.split("/messages/").nth(1).unwrap_or_default();

  if id == "silent" {
    return StatusCode::NO_CONTENT.into_response();
  }

  let mut message = holding(named, id, Some(TEXT), Some(HTML));
  message["flags"] = json!(moved(patch, "addFlags", "removeFlags", &message, "flags"));
  message["labelIds"] = json!(moved(patch, "addLabelIds", "removeLabelIds", &message, "labelIds"));

  if let Some(folder) = patch["folderName"].as_str() {
    message["folderName"] = json!(folder);
  }

  axum::Json(message).into_response()
}

/// What one field of a message stands at after the change: the names it held, with those added put on and
/// those taken off let go.
fn moved(patch: &Value, added: &str, off: &str, message: &Value, field: &str) -> Vec<String> {
  let held = list(message, field);
  let on = list(patch, added);
  let gone = list(patch, off);

  held
    .into_iter()
    .filter(|name| !gone.contains(name))
    .chain(on.into_iter().filter(|name| !gone.contains(name)))
    .collect()
}

/// The strings one field of a body holds, empty where it holds none.
fn list(body: &Value, field: &str) -> Vec<String> {
  body[field]
    .as_array()
    .map(|held| held.iter().filter_map(Value::as_str).map(str::to_owned).collect())
    .unwrap_or_default()
}

/// `POST /accounts/{accountName}/drafts`: the draft started, saved in the drafts folder and written in HTML.
fn started(named: &str, start: &Value) -> Response {
  let kind = if start["forward"].is_string() {
    "forward"
  } else if start["replyTo"].is_string() {
    "reply"
  } else {
    "new"
  };
  let subject = if kind == "new" { "" } else { "Re: Weekly plan" };

  (StatusCode::CREATED, axum::Json(draft(named, "d1", kind, json!([]), subject, json!([])))).into_response()
}

/// `PATCH /accounts/{accountName}/drafts/{draftId}`: the draft saved again with each field the call named
/// replacing its own, and every attachment the call did not name to keep taken off it.
fn rewritten(named: &str, path: &str, patch: &Value) -> Response {
  let id = path.split("/drafts/").nth(1).unwrap_or_default();
  let held = [
    attached_to("p1", "notes.pdf", "application/pdf", 2_048),
    attached_to("p2", "plan.txt", "text/plain", 512),
  ]
  .into_iter()
  .filter(|one| match patch["attachments"].as_array() {
    Some(keep) => keep.iter().any(|kept| kept["partId"] == one["partId"]),
    None => true,
  })
  .collect::<Vec<_>>();
  let mut saved = draft(
    named,
    id,
    "reply",
    given(patch, "to", json!([])),
    patch["subject"].as_str().unwrap_or("Re: Weekly plan"),
    json!(held),
  );

  saved["cc"] = given(patch, "cc", json!([]));
  saved["bcc"] = given(patch, "bcc", json!([]));
  saved["receiptRequested"] = given(patch, "receiptRequested", json!(false));

  if patch["body"].as_str().is_some_and(|body| body.contains("cid:lost@example.com")) {
    saved["missingPictures"] = json!(["lost@example.com"]);
  }

  axum::Json(saved).into_response()
}

/// What a field of a change stands at, or what the draft held where the change named it not.
fn given(patch: &Value, field: &str, unchanged: Value) -> Value {
  match patch.get(field) {
    Some(held) if !held.is_null() => held.clone(),
    _ => unchanged,
  }
}

/// `POST /accounts/{accountName}/drafts/{draftId}/attachments`: the draft with the file added, its bytes read
/// back out of the base64 the call carried.
fn attached(named: &str, file: &Value) -> Response {
  use base64::Engine as _;

  let bytes = base64::engine::general_purpose::STANDARD
    .decode(file["content"].as_str().unwrap_or_default())
    .unwrap_or_default();
  let name = match file["name"].as_str().map(str::trim) {
    Some(named) if !named.is_empty() => named.to_owned(),
    // A file the call named nothing keeps the name the service gives it.
    _ => "attachment".to_owned(),
  };
  let held = vec![attached_to(
    "a1",
    &name,
    file["mediaType"].as_str().unwrap_or_default(),
    bytes.len() as u64,
  )];

  (
    StatusCode::CREATED,
    axum::Json(draft(named, "d1", "reply", json!([]), "Re: Weekly plan", json!(held))),
  )
    .into_response()
}

/// `POST /accounts/{accountName}/sends`: the send, waiting for the moment it goes. A draft holding no
/// recipient is the refusal the route answers before anything waits.
fn queued(named: &str, new: &Value) -> Response {
  if new["draftId"].as_str() == Some("moved") {
    return (
      StatusCode::UNPROCESSABLE_ENTITY,
      axum::Json(json!({
        "code": "draft-changed", "error": "the draft changed after it was read: subject",
        "next": "read the draft again",
      })),
    )
      .into_response();
  }

  if new["draftId"].as_str() == Some("lacking") && new["acceptMissingPictures"].is_null() {
    return (
      StatusCode::UNPROCESSABLE_ENTITY,
      axum::Json(json!({
        "code": "missing-pictures", "error": LACKING,
        "next": "Read the draft again and tell the person which pictures are missing.",
      })),
    )
      .into_response();
  }

  if new["draftId"].as_str() == Some("empty") {
    return refused(StatusCode::UNPROCESSABLE_ENTITY, "no-recipients");
  }

  (
    StatusCode::CREATED,
    axum::Json(json!({
      "id": "s1",
      "accountName": named,
      "draftId": new["draftId"],
      "state": "waiting",
      "sendAt": new["sendAt"].as_i64().unwrap_or(MORNING + 10_000),
      "failure": null,
    })),
  )
    .into_response()
}

/// `DELETE /accounts/{accountName}/sends/{sendId}`: nothing at all while the send waits, and the conflict the
/// route answers once it has gone. The send that went is named `flown`, since `gone` is the name holding no
/// message at all.
fn taken_back(path: &str) -> Response {
  if path.ends_with("/flown") {
    return refused(StatusCode::CONFLICT, "conflict");
  }

  StatusCode::NO_CONTENT.into_response()
}

/// A draft of that account, as its route answers it: saved in the drafts folder, written in HTML, holding these
/// attachments.
fn draft(named: &str, id: &str, kind: &str, to: Value, subject: &str, attachments: Value) -> Value {
  json!({
    "id": id, "accountName": named, "kind": kind,
    "from": { "name": null, "address": format!("{named}@example.com") },
    "to": to, "cc": [], "bcc": [], "subject": subject,
    "body": "<p>the body the draft is written in</p>",
    "attachments": attachments, "receiptRequested": false,
    "inReplyTo": null, "references": [], "originalId": null, "changedAt": MORNING,
  })
}

/// One attachment of a draft, as its route answers it.
fn attached_to(part_id: &str, name: &str, media_type: &str, size: u64) -> Value {
  json!({ "partId": part_id, "name": name, "mediaType": media_type, "size": size })
}

/// The header a call carried, empty where it carried none.
fn header(request: &Request, name: &str) -> String {
  request
    .headers()
    .get(name)
    .and_then(|value| value.to_str().ok())
    .unwrap_or_default()
    .to_owned()
}

/// An account of the owner the call acted for.
fn account(named: &str) -> Value {
  json!({
    "name": named, "kind": "imap-smtp", "address": format!("{named}@example.com"), "position": 1,
    "settings": {}, "incomingServer": null, "outgoingServer": null, "unreadCount": 2, "reachable": true,
  })
}

/// A folder of that account.
fn folder(named: &str) -> Value {
  json!({
    "accountName": named, "name": "INBOX", "shortName": "INBOX", "role": "inbox", "position": 1,
    "unreadCount": 2, "totalCount": 3,
  })
}

/// A label of an account.
fn label() -> Value {
  json!({ "id": "L1", "name": "Work", "colour": "#ff0000", "position": 1 })
}

/// A message of that account: a page holds no body, a message read alone holds its text.
fn message(named: &str, id: &str, page: bool) -> Value {
  holding(named, id, (!page).then_some(TEXT), None)
}

/// A message of that account holding exactly these bodies.
fn holding(named: &str, id: &str, text: Option<&str>, html: Option<&str>) -> Value {
  json!({
    "id": id, "accountName": named, "threadId": "t1", "folderName": "INBOX",
    "internetMessageId": null, "inReplyTo": null, "references": [],
    "subject": "Weekly plan", "from": { "name": "Lead", "address": "lead@example.com" },
    "to": [{ "name": null, "address": format!("{named}@example.com") }], "cc": [], "bcc": [], "replyTo": [],
    "at": MORNING, "flags": ["\\Seen"], "labelIds": ["L1"], "receiptTo": null, "snippet": "the plan",
    "text": text, "html": html,
    "parts": [{ "partId": "1", "kind": "text", "mediaType": "text/plain", "charset": "utf-8",
                "encoding": "quoted-printable", "fileName": "notes.txt", "size": 32, "contentId": null }],
  })
}

/// A router served on a port of its own until its runtime ends, answered at its address.
async fn served(router: Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port reads"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

/// The receiver's acting-account route: the account each supervisor acts as, and what it says of the turn that
/// supervisor is answering.
async fn receiver(
  State((asked, turn)): State<(Shared, Turn)>,
  headers: HeaderMap,
  Query(query): Query<Vec<(String, String)>>,
) -> Response {
  let personal_round = match turn {
    Turn::Own => Some(true),
    Turn::Mixed => Some(false),
    Turn::Unasked => None,
  };

  let room = query.iter().find(|(name, _)| name == "room").map(|(_, value)| value.clone());

  acting_account(&headers, &query, RECEIVER_TOKEN, personal_round, |supervisor, token| {
    let mut asked = asked.lock().expect("the record opens");

    asked.acting.push((supervisor, token));
    asked.rooms.push(room);
  })
}

fn receiver_of(asked: Shared, turn: Turn) -> Router {
  Router::new().route("/acting-account", get(receiver)).with_state((asked, turn))
}

fn mail_of(asked: Shared) -> Router {
  Router::new().route("/{*rest}", any(mailboxes)).with_state(asked)
}

/// The stand-ins on ports of their own, beside a data root whose settings name them: the receiver answering as
/// `turn` says of the turn, a mail service answering what each owner holds, and an account service holding what
/// `paths` says of the first person on the machine's files.
async fn stand_ins_as(name: &str, turn: Turn, paths: Paths) -> (Shared, PathBuf) {
  let asked = Arc::new(Mutex::new(Asked::default()));
  let receiver = served(receiver_of(Arc::clone(&asked), turn)).await;
  let mail = served(mail_of(Arc::clone(&asked))).await;
  let (relations, account_service) = relations_at().await;

  if let Some(relation) = paths.relation() {
    relations
      .lock()
      .unwrap()
      .grant(&format!("user:{FIRST}"), relation, "mail/machine:files");
  }

  (asked, data_root(name, &receiver, &mail, &account_service))
}

/// A stand-in account service holding no relation yet, and its address.
async fn relations_at() -> (Relations, String) {
  let (relations, keys) = stand_in().await;
  let address = keys.into_iter().find(|(key, _)| key.ends_with("__ADDRESS")).expect("an address").1;

  (relations, address)
}

/// The same, with nothing written of the acting person on the machine's files: every case but one that reads or
/// writes a path of this machine.
async fn stand_ins(name: &str, turn: Turn) -> (Shared, PathBuf) {
  stand_ins_as(name, turn, Paths::Closed).await
}

/// A data root whose `env/mail.toml` names the mail service's address, the receiver's and the account service's,
/// as the deployment's own file stands them.
fn data_root(name: &str, receiver: &str, mail: &str, account_service: &str) -> PathBuf {
  let root = std::env::temp_dir().join(format!("bmo-mail-tool-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&root);

  std::fs::create_dir_all(root.join("env")).expect("the data root is made");
  std::fs::write(
    root.join("env/mail.toml"),
    format!(
      "[server]\nlisten = \"{}\"\ntoken = \"{TOKEN}\"\n\
       [receiver]\naddress = \"{receiver}\"\ntoken = \"{RECEIVER_TOKEN}\"\n\
       [account_service]\naddress = \"{account_service}\"\ntoken = \"{ACCOUNT_TOKEN}\"\n",
      mail.trim_start_matches("http://")
    ),
  )
  .expect("the settings are written");

  // One file standing on the machine the call runs on, for the entry that attaches a file by its path.
  std::fs::write(root.join(ATTACHED), ATTACHED_BYTES).expect("the file to attach is written");

  root
}

/// The path `mail_draft_attach` is called with, and the bytes standing there.
fn attached_file(root: &Path) -> PathBuf {
  root.join(ATTACHED)
}

/// A call as the tool host hands it: the entry, the session's holder, and the deployment the record names.
fn call(root: &Path, entry: &str, holder: &str, arguments: Value) -> String {
  json!({
    "protocol": 1,
    "kind": "call",
    "entry": full_name(entry),
    "arguments": arguments,
    "session": {
      "holderName": holder, "namespaces": ["bmo"], "capabilities": ["room.tools"], "grants": [],
      "variables": { "BMO_DATA_DIR": root.to_string_lossy() }, "createdAt": 1,
    },
  })
  .to_string()
}

fn lines(result: &Value) -> String {
  assert_eq!(result["isError"], json!(false), "an answer: {result}");

  result["content"][0]["text"].as_str().expect("the answer reads").to_owned()
}

fn record(asked: &Shared) -> Asked {
  let held = asked.lock().expect("the record opens");

  Asked {
    acting: held.acting.clone(),
    rooms: held.rooms.clone(),
    service: held.service.clone(),
  }
}

/// The entries that reach the mail service, each with the arguments that reach one route: the reading eight, the
/// writing six, and nothing of `mail_sent`, which reaches the person's own machine and no route and stands in
/// `tests/sent_mail.rs`.
fn service_calls(root: &Path) -> Vec<(&'static str, Value)> {
  vec![
    ("mail_accounts", json!({ "after": 1, "limit": 10 })),
    ("mail_folders", json!({ "accountName": "box", "after": 1 })),
    ("mail_labels", json!({ "accountName": "box", "limit": 10 })),
    (
      "mail_messages",
      json!({ "accountName": "box", "folderName": "INBOX", "q": "plan", "before": 1, "limit": 5 }),
    ),
    ("mail_message", json!({ "accountName": "box", "messageId": "m1" })),
    ("mail_thread", json!({ "accountName": "box", "threadId": "t1", "folderName": "INBOX" })),
    ("mail_draft_read", json!({ "accountName": "box", "draftId": "d1" })),
    ("mail_send_read", json!({ "accountName": "box", "sendId": "s1" })),
    (
      "mail_update",
      json!({ "accountName": "box", "messageId": "m1", "addFlags": ["\\Flagged"], "folderName": "Archive" }),
    ),
    ("mail_draft", json!({ "accountName": "box", "replyTo": "m1", "replyAll": true })),
    (
      "mail_draft_update",
      json!({ "accountName": "box", "draftId": "d1", "subject": "Weekly plan" }),
    ),
    (
      "mail_draft_attach",
      json!({ "accountName": "box", "draftId": "d1", "path": attached_file(root) }),
    ),
    ("mail_send", json!({ "accountName": "box", "draftId": "d1", "revision": REVISION })),
    ("mail_send_cancel", json!({ "accountName": "box", "sendId": "s1" })),
  ]
}

/// Every entry the executable answers but `mail_sent`, which stands in `tests/sent_mail.rs`.
fn but_sent() -> Vec<String> {
  entries()
    .map(|entry| entry.name().to_owned())
    .filter(|name| name != "mail_sent")
    .collect()
}

/// Names in order, since the registry answers the entries in no order an author may rely on.
fn sorted(names: impl IntoIterator<Item = impl Into<String>>) -> Vec<String> {
  let mut names: Vec<String> = names.into_iter().map(Into::into).collect();

  names.sort();
  names
}

#[tokio::test]
async fn every_entry_asks_the_receiver_first_and_the_service_as_that_person_alone() {
  // The person holds `editor` on the machine's files, so the one entry reading a file of this machine is seen to
  // read it.
  let (asked, root) = stand_ins_as("road", Turn::Own, Paths::Open).await;
  let calls = service_calls(&root);

  assert_eq!(
    sorted(calls.iter().map(|(name, _)| *name)),
    sorted(but_sent()),
    "every entry the executable answers is held here"
  );

  for (entry, arguments) in &calls {
    let result = answer(&call(&root, entry, "u60", arguments.clone()), morning()).await;

    assert_eq!(result["isError"], json!(false), "{entry}: {result}");
  }

  let record = record(&asked);

  assert_eq!(
    record.acting,
    vec![("u60".to_owned(), RECEIVER_TOKEN.to_owned()); calls.len()],
    "every entry asks the receiver as the session's own holder, and no argument names another"
  );
  assert!(
    record.service.iter().all(|call| call.owner == FIRST),
    "{:?}: every call of the service carries the acting account as its owner key",
    record.service
  );
  assert_eq!(
    record.service.iter().map(|call| call.line.as_str()).collect::<Vec<_>>(),
    vec![
      "GET /accounts?after=1&limit=10",
      "GET /accounts/box/folders?after=1",
      "GET /accounts/box/labels?limit=10",
      "GET /accounts/box/messages?folderName=INBOX&q=plan&before=1&limit=5",
      "GET /accounts/box/messages/m1",
      "GET /accounts/box/threads/t1?folderName=INBOX",
      "GET /accounts/box/drafts/d1",
      "GET /accounts/box/sends/s1",
      "PATCH /accounts/box/messages/m1",
      "POST /accounts/box/drafts",
      "PATCH /accounts/box/drafts/d1",
      "POST /accounts/box/drafts/d1/attachments",
      "POST /accounts/box/sends",
      "DELETE /accounts/box/sends/s1",
    ],
    "every entry asks its own route, under the route's own names and fields"
  );
}

#[tokio::test]
async fn the_receiver_is_asked_of_the_room_the_call_comes_from() {
  let (asked, root) = stand_ins("room", Turn::Own).await;
  let arguments = json!({ "accountName": "box", "messageId": "m1" });

  std::fs::write(
    root.join("run.json"),
    json!({ "person": false, "env": { "BMO_RUN_CHAT": "-910" } }).to_string(),
  )
  .expect("the run is written");

  let mut placed: Value =
    serde_json::from_str(&call(&root, "mail_message", "u60", arguments.clone())).expect("the call reads");

  placed["session"]["labels"] = json!({ "place": root });
  lines(&answer(&placed.to_string(), morning()).await);
  lines(&answer(&call(&root, "mail_message", "u60", arguments), morning()).await);

  assert_eq!(record(&asked).rooms, vec![Some("-910".to_owned()), None]);
}

#[tokio::test]
async fn a_turn_whose_words_are_not_all_one_persons_is_refused_before_anything_is_touched() {
  let (asked, root) = stand_ins("mixed", Turn::Mixed).await;
  let calls = service_calls(&root);

  for (index, (entry, arguments)) in calls.iter().enumerate() {
    let why = refusal_text(&answer(&call(&root, entry, "u60", arguments.clone()), morning()).await);

    assert!(
      why.contains("is answering a turn whose words are not all its own person's"),
      "{entry}: {why}"
    );
    let record = record(&asked);

    assert_eq!(record.acting.len(), index + 1, "{entry}: the receiver is asked, and nothing else");
    assert!(record.service.is_empty(), "{entry}: no mailbox is touched: {:?}", record.service);
  }
}

#[tokio::test]
async fn a_receiver_that_says_nothing_of_the_turn_acts_for_no_one() {
  let (asked, root) = stand_ins("unasked", Turn::Unasked).await;

  for (entry, arguments) in service_calls(&root) {
    let why = refusal_text(&answer(&call(&root, entry, "u60", arguments), morning()).await);

    assert!(why.contains("said nothing of whose words u60 is answering"), "{entry}: {why}");
    assert!(
      record(&asked).service.is_empty(),
      "{entry}: a reading the receiver gives not is no opening"
    );
  }
}

#[tokio::test]
async fn a_supervisor_standing_for_no_account_of_its_own_is_refused() {
  let (asked, root) = stand_ins("no-account", Turn::Own).await;

  for (entry, arguments) in service_calls(&root) {
    let why = refusal_text(&answer(&call(&root, entry, "bmo", arguments), morning()).await);

    assert!(why.contains("bmo has no account of its own to act as"), "{entry}: {why}");
    assert!(why.contains("no-owner-account"), "{entry}: {why}");
  }

  let why = refusal_text(&answer(&call(&root, "mail_accounts", "unit-12", json!({})), morning()).await);

  assert!(why.contains("unit-12 has no account of its own to act as"), "{why}");
  assert!(why.contains("units-supervisor"), "{why}");

  let why = refusal_text(&answer(&call(&root, "mail_accounts", "actor-01", json!({})), morning()).await);

  assert!(why.contains("actor-01 has no account of its own to act as"), "{why}");
  assert!(why.contains("unknown-supervisor"), "{why}");
  assert!(record(&asked).service.is_empty(), "no account of its own, so no reading at all");
}

#[tokio::test]
async fn a_session_naming_no_holder_is_refused_without_asking_anyone() {
  let (asked, root) = stand_ins("no-holder", Turn::Own).await;

  let why = refusal_text(&answer(&call(&root, "mail_accounts", "", json!({})), morning()).await);

  assert!(why.contains("names no one holding it"), "{why}");
  let record = record(&asked);

  assert!(
    record.acting.is_empty() && record.service.is_empty(),
    "{record:?}: no unit is asked at all"
  );
}

#[tokio::test]
async fn an_argument_naming_an_owner_or_a_standing_is_refused_and_reaches_nothing() {
  let (asked, root) = stand_ins("stray", Turn::Own).await;

  for (entry, mut arguments) in service_calls(&root) {
    arguments["ownerKey"] = json!(SECOND);
    arguments["account"] = json!(SECOND);
    arguments["editor"] = json!(true);

    let why = refusal_text(&answer(&call(&root, entry, "u60", arguments), morning()).await);

    assert!(why.contains("The arguments are not the tool's"), "{entry}: {why}");
  }

  let record = record(&asked);

  assert!(
    record.service.is_empty(),
    "no stray argument opens another's mailbox or this machine: {record:?}"
  );
}

#[tokio::test]
async fn an_html_body_stands_in_the_answer_where_the_call_asked_or_no_text_does() {
  let (_, root) = stand_ins("html", Turn::Own).await;

  // A message holding both bodies, asked with nothing said of HTML: the text stands, the HTML does not.
  let unasked = message_held(&root, "both", None).await;

  assert_eq!(unasked["structuredContent"]["text"], json!(TEXT));
  assert_eq!(unasked["structuredContent"]["html"], Value::Null, "the HTML is left out: {unasked}");
  assert!(lines(&unasked).ends_with(TEXT), "the reading holds the text alone: {}", lines(&unasked));

  // The same message, the argument given as false: the same answer.
  let denied = message_held(&root, "both", Some(false)).await;

  assert_eq!(denied["structuredContent"]["html"], Value::Null);

  // The same message, asked for HTML: the route's object stands as it is.
  let asked = message_held(&root, "both", Some(true)).await;

  assert_eq!(asked["structuredContent"]["text"], json!(TEXT));
  assert_eq!(asked["structuredContent"]["html"], json!(HTML));

  // A message whose only body is HTML keeps it, asked or not.
  let only = message_held(&root, "html", None).await;

  assert_eq!(only["structuredContent"]["text"], Value::Null);
  assert_eq!(only["structuredContent"]["html"], json!(HTML), "no text, so the HTML stands: {only}");
  assert!(lines(&only).contains("the body is HTML:"), "{}", lines(&only));
  assert_eq!(message_held(&root, "html", Some(true)).await["structuredContent"]["html"], json!(HTML));

  // One conversation, held to the same rule message by message.
  let unasked = thread_held(&root, None).await;

  let with_text = &unasked["structuredContent"]["messages"][0];
  let with_html_only = &unasked["structuredContent"]["messages"][1];

  assert_eq!(with_text["html"], Value::Null, "the message holding a text: {with_text}");
  assert_eq!(
    with_html_only["html"],
    json!(ONLY_HTML),
    "the message holds HTML alone: {with_html_only}"
  );

  let asked = thread_held(&root, Some(true)).await;

  assert_eq!(asked["structuredContent"]["messages"][0]["html"], json!(HTML));
  assert_eq!(asked["structuredContent"]["messages"][1]["html"], json!(ONLY_HTML));
}

/// One message of the stand-in service, read as the call says of its HTML body.
async fn message_held(root: &Path, id: &str, html: Option<bool>) -> Value {
  let mut arguments = json!({ "accountName": "box", "messageId": id });

  if let Some(html) = html {
    arguments["html"] = json!(html);
  }

  answer(&call(root, "mail_message", "u60", arguments), morning()).await
}

/// One conversation of the stand-in service, read as the call says of its HTML body.
async fn thread_held(root: &Path, html: Option<bool>) -> Value {
  let mut arguments = json!({ "accountName": "box", "threadId": "t1" });

  if let Some(html) = html {
    arguments["html"] = json!(html);
  }

  answer(&call(root, "mail_thread", "u60", arguments), morning()).await
}

#[tokio::test]
async fn the_services_own_refusals_come_back_with_their_code_and_sentence() {
  let (_, root) = stand_ins("refused", Turn::Own).await;

  let why = refusal_text(
    &answer(
      &call(&root, "mail_message", "u60", json!({ "accountName": "box", "messageId": "gone" })),
      morning(),
    )
    .await,
  );

  assert!(why.contains("the mail service answered 404 not-found: "), "{why}");

  let why = refusal_text(
    &answer(&call(&root, "mail_folders", "u60", json!({ "accountName": "not-yours" })), morning()).await,
  );

  assert!(why.contains("the mail service answered 403 forbidden"), "{why}");
  assert!(why.contains("Only the account's owner may do this."), "{why}");
  assert!(why.contains("Next: ask the owner to add the account."), "{why}");
}

#[tokio::test]
async fn a_call_for_an_entry_this_tool_does_not_answer_says_so() {
  let (asked, root) = stand_ins("unknown-entry", Turn::Own).await;

  let why = refusal_text(&answer(&call(&root, "not_here", "u60", json!({})), morning()).await);

  assert!(why.starts_with("ERROR: no entry of this tool is named bmo/not_here"), "{why}");
  let record = record(&asked);

  assert!(
    record.acting.is_empty() && record.service.is_empty(),
    "{record:?}: an unknown entry asks nothing"
  );
}

#[tokio::test]
async fn a_call_handed_no_data_root_says_the_tool_is_not_set_up() {
  let mut handed = json!({
    "protocol": 1, "kind": "call", "entry": "bmo/mail_accounts", "arguments": {},
    "session": { "holderName": "u60", "namespaces": ["bmo"], "capabilities": ["room.tools"], "grants": [] },
  });

  handed["session"]["variables"] = json!({});

  let why = refusal_text(&answer(&handed.to_string(), morning()).await);

  assert!(why.starts_with("ERROR: the session record names no data root in BMO_DATA_DIR"), "{why}");
}

#[tokio::test]
async fn a_person_holding_no_mail_account_is_answered_an_empty_list() {
  let folder = scratch("accounts", "none");
  let (standing, mail, _relations) = service(&folder, true).await;
  let asked = Arc::new(Mutex::new(Asked::default()));
  let receiver = served(receiver_of(Arc::clone(&asked), Turn::Own)).await;
  let (_machine, account_service) = relations_at().await;
  let root = data_root("store-none", &receiver, &mail, &account_service);

  assert_eq!(
    standing.accounts.count().await.expect("the store answers"),
    0,
    "a store holding no account"
  );

  let result = answer(&call(&root, "mail_accounts", NO_MAIL, json!({})), morning()).await;

  assert_eq!(result["isError"], json!(false), "{result}");
  assert_eq!(result["structuredContent"], json!({ "items": [], "more": false }));
  assert_eq!(lines(&result), "Nothing stands there.");

  let why = refusal_text(
    &answer(&call(&root, "mail_folders", NO_MAIL, json!({ "accountName": "nothing" })), morning()).await,
  );

  assert!(why.contains("the mail service answered 404 not-found"), "{why}");

  // A person holding no account is refused a write the same way: no mailbox of anyone's is touched.
  let why = refusal_text(
    &answer(
      &call(
        &root,
        "mail_update",
        NO_MAIL,
        json!({ "accountName": "nothing", "messageId": "m1", "addFlags": ["\\Seen"] }),
      ),
      morning(),
    )
    .await,
  );

  assert!(why.contains("the mail service answered 404 not-found"), "{why}");
}

#[tokio::test]
async fn two_people_of_a_scratch_store_are_answered_their_own_accounts_alone() {
  let folder = scratch("accounts", "two-people");
  let (standing, mail, _relations) = service(&folder, true).await;
  let first = keep_account(&standing, FIRST, "first").await;
  let second = keep_account(&standing, SECOND, "other").await;
  let asked = Arc::new(Mutex::new(Asked::default()));
  let receiver = served(receiver_of(Arc::clone(&asked), Turn::Own)).await;
  let (_machine, account_service) = relations_at().await;
  let root = data_root("store-two", &receiver, &mail, &account_service);

  let result = answer(&call(&root, "mail_accounts", "u60", json!({})), morning()).await;
  let items = result["structuredContent"]["items"].as_array().expect("a page of accounts");

  assert_eq!(items.len(), 1, "{result}: one account, the one the person holds");
  assert_eq!(items[0]["name"], json!(first.name));
  assert!(!lines(&result).contains(&second.address), "nothing of the other: {}", lines(&result));

  let result = answer(&call(&root, "mail_accounts", "u61", json!({})), morning()).await;

  assert_eq!(result["structuredContent"]["items"][0]["name"], json!(second.name));
  assert!(!lines(&result).contains(&first.address), "nothing of the first: {result}");

  // The other's account names nothing at all under this person's own key.
  let why = refusal_text(
    &answer(&call(&root, "mail_folders", "u60", json!({ "accountName": second.name })), morning()).await,
  );

  assert!(why.contains("the mail service answered 404 not-found"), "{why}");

  // A write to that account is answered the same way: no mailbox of the other's is touched.
  let why = refusal_text(
    &answer(
      &call(
        &root,
        "mail_update",
        "u60",
        json!({ "accountName": second.name, "messageId": "m1", "addFlags": ["\\Flagged"] }),
      ),
      morning(),
    )
    .await,
  );

  assert!(why.contains("the mail service answered 404 not-found"), "{why}");
  assert!(record(&asked).acting.contains(&("u60".to_owned(), RECEIVER_TOKEN.to_owned())));
}

#[test]
fn every_entry_the_manifest_declares_is_answered_and_its_schemas_stand_beside_it() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join(bmo_mail::tool::TOOL);
  let kept =
    |file: &str| std::fs::read_to_string(folder.join(file)).unwrap_or_else(|why| panic!("{file}: {why}"));
  let manifest: toml::Value = toml::from_str(&kept("tool.toml")).expect("the manifest reads");
  let tool = manifest["tool"].as_table().expect("the manifest names its tool");

  assert_eq!(tool["name"].as_str(), Some(bmo_mail::tool::TOOL), "the tool is named for its folder");
  assert_eq!(tool["protocol"].as_integer(), Some(1), "the host's call protocol");

  let declared = manifest["entry"].as_array().expect("the manifest declares its entries");

  assert_eq!(
    sorted(
      declared
        .iter()
        .map(|entry| entry["name"].as_str().expect("an entry names itself").to_owned())
    ),
    sorted(entries().map(|entry| entry.name().to_owned())),
    "the manifest declares every entry the executable answers, and no other"
  );

  for declared in declared {
    let name = declared["name"].as_str().expect("an entry names itself");
    let entry = held(&full_name(name)).unwrap_or_else(|| panic!("{name}: declared and answering nothing"));
    assert_eq!(declared["namespace"].as_str(), Some(bmo_mail::tool::NAMESPACE), "{name}: its namespace");
    assert!(
      declared["capabilities"].as_array().is_some_and(|held| held.len() == 1),
      "{name}: a supervisor's record holds the one capability it asks"
    );
    assert!(
      declared["description"].as_str().is_some_and(|line| !line.is_empty()),
      "{name} says what it does"
    );
    let reads = READING.contains(&name);
    let hint = |key: &str| {
      declared
        .get("hints")
        .and_then(toml::Value::as_table)
        .and_then(|hints| hints.get(key))
        .and_then(toml::Value::as_bool)
    };

    assert_eq!(
      hint("read_only").unwrap_or(false),
      reads,
      "{name}: one changing nothing marks `read_only`, one changing something leaves it out for `act`"
    );
    assert_eq!(
      hint("destructive").unwrap_or(false),
      name == "mail_send",
      "{name}: only a mail going out to its recipients carries the host's destructive hint"
    );
    assert_eq!(
      hint("open_world"),
      Some(true),
      "{name}: every entry reaches a mailbox on a mail server, off this machine"
    );

    let schemas = entry.schemas();
    let input = declared["input"].as_str().expect("an entry names its input schema");

    assert_eq!(
      kept(input),
      schemas.input,
      "cargo run --example tool_schemas writes {name}'s input again"
    );

    match (declared.get("output").and_then(toml::Value::as_str), schemas.output) {
      (Some(file), Some(written)) => assert_eq!(kept(file), written, "{name}'s output schema"),
      (None, None) => {}
      (Some(file), None) => panic!("{name}: the manifest names {file}, the entry answers no object"),
      (None, Some(_)) => panic!("{name}: the entry answers an object the manifest does not name"),
    }

    let manual = declared["manual"].as_str().expect("an entry names its manual");

    assert!(!manual.contains(".."), "{manual}: a manual stands inside the tool's folder");
    assert!(folder.join(manual).is_file(), "{name}: the manual it names stands beside the manifest");
  }
}

// ------------------------------------------------------------------------------------ the writing entries

/// The body the `nth` call of the stand-in service carried, read as JSON.
fn sent_body(asked: &Shared, nth: usize) -> Value {
  let held = record(asked);
  let call = held
    .service
    .get(nth)
    .unwrap_or_else(|| panic!("only {} calls of the service were made", held.service.len()));

  assert!(!call.body.is_empty(), "{} carried no body at all", call.line);

  serde_json::from_str(&call.body).expect("the body an entry sent reads as JSON")
}

/// A draft entry answers how the draft stands, never the body it is written in.
fn assert_no_draft_body(answered: &Value) {
  assert_eq!(
    answered["structuredContent"]["body"],
    json!(""),
    "no body stands in the answer: {answered}"
  );
  assert!(
    !lines(answered).contains("the body the draft is written in"),
    "the reading holds no body either: {}",
    lines(answered)
  );
}

#[tokio::test]
async fn a_change_of_a_message_carries_only_what_the_call_named() {
  let (asked, root) = stand_ins("changed", Turn::Own).await;
  let changed = answer(
    &call(
      &root,
      "mail_update",
      "u60",
      json!({
        "accountName": "box",
        "messageId": "m1",
        "addFlags": ["\\Flagged"],
        "removeFlags": ["\\Seen"],
        "addLabelIds": ["L2"],
        "folderName": "Archive",
      }),
    ),
    morning(),
  )
  .await;

  assert_eq!(
    sent_body(&asked, 0),
    json!({
      "addFlags": ["\\Flagged"],
      "removeFlags": ["\\Seen"],
      "addLabelIds": ["L2"],
      "folderName": "Archive",
    }),
    "the route's own fields, and nothing the call did not name"
  );
  assert_eq!(changed["structuredContent"]["flags"], json!(["\\Flagged"]));
  assert_eq!(changed["structuredContent"]["labelIds"], json!(["L1", "L2"]));
  assert_eq!(changed["structuredContent"]["folderName"], json!("Archive"), "the folder it moved to");
  assert_eq!(changed["structuredContent"]["text"], Value::Null, "a change answers no body");
  assert_eq!(changed["structuredContent"]["html"], Value::Null);

  let read = lines(&changed);

  assert!(read.contains("flags: \\Flagged"), "{read}");
  assert!(read.contains("labels: L1, L2"), "{read}");
  assert!(read.contains(&format!("account: box-{FIRST}  folder: Archive")), "{read}");
  assert!(read.contains("id: m1"), "the line names the id that opens it: {read}");
  assert!(!read.contains(TEXT), "a change answers how a message stands, not what it says: {read}");

  // A move a server answered with nothing says so, and names the step that finds the message again.
  let moved = answer(
    &call(
      &root,
      "mail_update",
      "u60",
      json!({ "accountName": "box", "messageId": "silent", "folderName": "Archive" }),
    ),
    morning(),
  )
  .await;

  assert_eq!(moved["isError"], json!(false), "{moved}");
  assert_eq!(moved["structuredContent"], Value::Null, "the route answered nothing of its own");
  assert!(lines(&moved).contains("list the folder again"), "{}", lines(&moved));
}

#[tokio::test]
async fn a_change_says_which_pictures_its_body_names_and_the_draft_lacks() {
  let (_, root) = stand_ins("missing", Turn::Own).await;
  let written = |body: &'static str| {
    let call = call(
      &root,
      "mail_draft_update",
      "u60",
      json!({ "accountName": "box", "draftId": "d1", "body": body }),
    );

    async move { answer(&call, morning()).await }
  };
  let whole = written("<p>written by the call</p>").await;
  let lacking = written("<img src=\"cid:lost@example.com\">").await;
  let said = lines(&lacking);

  assert!(!lines(&whole).contains("missing pictures"), "{}", lines(&whole));
  assert_eq!(lacking["structuredContent"]["missingPictures"], json!(["lost@example.com"]));
  assert!(said.contains("missing pictures: \"lost@example.com\""), "{said}");
  assert!(
    said.contains("acceptMissingPictures"),
    "the way to send it without them is named: {said}"
  );
}

#[tokio::test]
async fn a_send_carries_the_missing_pictures_the_person_accepted_and_no_other() {
  let (asked, root) = stand_ins("accepted", Turn::Own).await;
  let mut lacking = json!({ "accountName": "box", "draftId": "lacking", "revision": REVISION });
  let why = refusal_text(&answer(&call(&root, "mail_send", "u60", lacking.clone()), morning()).await);

  assert_eq!(
    sent_body(&asked, 0),
    json!({ "draftId": "lacking", "sendAt": null, "revision": REVISION }),
    "nothing the call did not name is accepted for it"
  );
  assert!(why.contains(&format!("422 missing-pictures: {LACKING}")), "{why}");
  assert!(
    why.ends_with("Next: Read the draft again and tell the person which pictures are missing."),
    "{why}"
  );

  lacking["acceptMissingPictures"] = json!(["lost@example.com"]);

  let sent = answer(&call(&root, "mail_send", "u60", lacking), morning()).await;

  assert_eq!(sent_body(&asked, 1)["acceptMissingPictures"], json!(["lost@example.com"]));
  assert_eq!(sent["structuredContent"]["state"], json!("waiting"), "{sent}");
}

#[tokio::test]
async fn a_send_that_failed_says_what_to_do_next() {
  let (_, root) = stand_ins("failed", Turn::Own).await;

  for (id, why, next) in [
    ("stopped", "the draft changed after it was read: body", "ask them again"),
    ("lacking", LACKING, "acceptMissingPictures"),
    ("unanswered", "the connection was closed", "only where they say so"),
  ] {
    let failed = answer(
      &call(&root, "mail_send_read", "u60", json!({ "accountName": "box", "sendId": id })),
      morning(),
    )
    .await;
    let said = lines(&failed);

    assert_eq!(failed["structuredContent"]["state"], json!("failed"));
    assert!(said.contains(&format!("it failed: {why}")), "{said}");
    assert!(said.contains(next), "{id}: {said}");
  }
}

#[tokio::test]
async fn a_draft_is_made_and_written_under_the_persons_own_key() {
  let (asked, root) = stand_ins("drafts", Turn::Own).await;
  let made = answer(
    &call(
      &root,
      "mail_draft",
      "u60",
      json!({ "accountName": "box", "replyTo": "m1", "replyAll": true }),
    ),
    morning(),
  )
  .await;

  assert_eq!(sent_body(&asked, 0), json!({ "replyTo": "m1", "replyAll": true, "forward": null }));
  assert_eq!(made["structuredContent"]["kind"], json!("reply"));
  assert_eq!(made["structuredContent"]["id"], json!("d1"), "the id every later entry takes");
  assert!(lines(&made).contains("draft: d1"), "{}", lines(&made));
  assert_no_draft_body(&made);

  let written = answer(
    &call(
      &root,
      "mail_draft_update",
      "u60",
      json!({
        "accountName": "box",
        "draftId": "d1",
        "to": [{ "name": "Lead", "address": "lead@example.com" }],
        "subject": "Weekly plan",
        "body": "<p>written by the call</p>",
        "attachments": [{ "partId": "p2" }],
        "receiptRequested": true,
      }),
    ),
    morning(),
  )
  .await;

  assert_eq!(
    sent_body(&asked, 1),
    json!({
      "to": [{ "name": "Lead", "address": "lead@example.com" }],
      "subject": "Weekly plan",
      "body": "<p>written by the call</p>",
      "attachments": [{ "partId": "p2", "name": "", "mediaType": "", "size": 0 }],
      "receiptRequested": true,
    }),
    "each field the call named replaces the draft's own, and an attachment is named by its part alone"
  );
  assert_eq!(
    written["structuredContent"]["attachments"],
    json!([{ "partId": "p2", "name": "plan.txt", "mediaType": "text/plain", "size": 512 }]),
    "the attachment the call left out is off the draft"
  );
  assert_eq!(written["structuredContent"]["receiptRequested"], json!(true));
  assert_no_draft_body(&written);

  // A change naming no field never saves the draft unchanged.
  let why = refusal_text(
    &answer(
      &call(&root, "mail_draft_update", "u60", json!({ "accountName": "box", "draftId": "d1" })),
      morning(),
    )
    .await,
  );

  assert!(why.contains("names nothing to change"), "{why}");
  assert_eq!(record(&asked).service.len(), 2, "the empty change reached no route");

  for (nth, field) in [(2, "lead"), (3, "leadText")] {
    answer(
      &call(
        &root,
        "mail_draft_update",
        "u60",
        json!({ "accountName": "box", "draftId": "d1", field: "the new text alone" }),
      ),
      morning(),
    )
    .await;

    assert_eq!(
      sent_body(&asked, nth),
      json!({ field: "the new text alone" }),
      "{field} is a change of its own and reaches the route as it was given"
    );
  }
}

#[tokio::test]
async fn a_file_is_attached_from_a_path_on_this_machine() {
  use base64::Engine as _;

  let (asked, root) = stand_ins_as("file", Turn::Own, Paths::Open).await;
  let path = attached_file(&root);
  let attached = answer(
    &call(
      &root,
      "mail_draft_attach",
      "u60",
      json!({ "accountName": "box", "draftId": "d1", "path": path, "mediaType": "text/plain" }),
    ),
    morning(),
  )
  .await;
  let sent = sent_body(&asked, 0);

  assert_eq!(sent["name"], json!(ATTACHED), "the file's own name stands where the call names none");
  assert_eq!(sent["mediaType"], json!("text/plain"));
  assert_eq!(
    base64::engine::general_purpose::STANDARD
      .decode(sent["content"].as_str().expect("the content the entry sent")),
    Ok(ATTACHED_BYTES.to_vec()),
    "the bytes carried to the route are the file's own"
  );
  assert_eq!(
    attached["structuredContent"]["attachments"][0]["size"],
    json!(ATTACHED_BYTES.len()),
    "the draft answers the file as the route stands it"
  );
  assert_no_draft_body(&attached);

  // A name the call gives stands instead of the file's own, and a type left out is the service's to give.
  answer(
    &call(
      &root,
      "mail_draft_attach",
      "u60",
      json!({ "accountName": "box", "draftId": "d1", "path": path, "name": "notes for the week.txt" }),
    ),
    morning(),
  )
  .await;
  let renamed = sent_body(&asked, 1);

  assert_eq!(renamed["name"], json!("notes for the week.txt"));
  assert_eq!(renamed["mediaType"], json!(""));
}

#[tokio::test]
async fn a_path_holding_no_file_is_refused_before_anything_is_sent() {
  let (asked, root) = stand_ins_as("paths", Turn::Own, Paths::Open).await;
  let huge = root.join("huge.bin");
  let bound = (bmo_mail::http::BODY_LIMIT as u64 / 4) * 3;

  std::fs::File::create(&huge)
    .expect("a file is made")
    .set_len(bound + 1)
    .expect("the file stands past one call");

  for (path, why_it) in [
    (json!("attached.txt"), "must name a file from its root"),
    (json!(root.join("nowhere.txt")), "there is no file to attach at"),
    (json!(&root), "is not a file that can be attached"),
    (json!(&huge), "past what one call carries"),
  ] {
    let why = refusal_text(
      &answer(
        &call(
          &root,
          "mail_draft_attach",
          "u60",
          json!({ "accountName": "box", "draftId": "d1", "path": path }),
        ),
        morning(),
      )
      .await,
    );

    assert!(why.contains(why_it), "{path}: {why}");
  }

  assert!(
    record(&asked).service.is_empty(),
    "no file read, so nothing sent: {:?}",
    record(&asked).service
  );
}

#[tokio::test]
async fn a_path_of_this_machine_is_closed_to_a_person_not_holding_editor_on_its_files() {
  /// What the entry answers a call whose person may not have a file of this machine read.
  const CLOSED: &str = "files are not attached from this machine for this account yet, and the draft can be written without one";

  for (case, answered) in [("nothing", Paths::Closed), ("member", Paths::Member)] {
    let (asked, root) = stand_ins_as(&format!("closed-{case}"), Turn::Own, answered).await;

    // One path standing there and one standing nowhere: what answers is the door, never what stands behind it.
    for path in [attached_file(&root), root.join("nowhere.txt")] {
      let why = refusal_text(
        &answer(
          &call(
            &root,
            "mail_draft_attach",
            "u60",
            json!({ "accountName": "box", "draftId": "d1", "path": path }),
          ),
          morning(),
        )
        .await,
      );

      assert_eq!(why, CLOSED, "{case}: a call naming {}", path.display());
    }

    let record = record(&asked);

    assert_eq!(
      record.acting.len(),
      2,
      "{case}: the person is still decided before the door is answered"
    );
    assert!(
      record.service.is_empty(),
      "{case}: nothing of this machine was read, and nothing was sent: {:?}",
      record.service
    );
  }
}

#[tokio::test]
async fn a_send_waits_for_the_undo_span_and_never_goes_at_once() {
  let (asked, root) = stand_ins("send", Turn::Own).await;
  let waited = answer(
    &call(
      &root,
      "mail_send",
      "u60",
      json!({ "accountName": "box", "draftId": "d1", "revision": REVISION }),
    ),
    morning(),
  )
  .await;

  assert_eq!(
    sent_body(&asked, 0),
    json!({ "draftId": "d1", "sendAt": null, "revision": REVISION }),
    "no time named, so the account's own span decides when it goes"
  );
  assert_eq!(waited["structuredContent"]["state"], json!("waiting"));
  assert_eq!(waited["structuredContent"]["sendAt"], json!(MORNING + 10_000));

  let read = lines(&waited);

  assert!(read.contains("state: waiting"), "{read}");
  assert!(read.contains("bmo/mail_send_cancel"), "the way back is named: {read}");
  assert!(read.contains("bmo/mail_send_read"), "the way to see it went is named: {read}");

  // A moment still to come stands as the call gave it.
  let later = MORNING + 5_000;
  let scheduled = answer(
    &call(
      &root,
      "mail_send",
      "u60",
      json!({ "accountName": "box", "draftId": "d1", "revision": REVISION, "sendAt": later }),
    ),
    morning(),
  )
  .await;

  assert_eq!(sent_body(&asked, 1), json!({ "draftId": "d1", "sendAt": later, "revision": REVISION }));
  assert_eq!(scheduled["structuredContent"]["sendAt"], json!(later));

  // A moment already past is the one argument that would send at once: refused, and no send is made.
  let why = refusal_text(
    &answer(
      &call(
        &root,
        "mail_send",
        "u60",
        json!({ "accountName": "box", "draftId": "d1", "revision": REVISION, "sendAt": MORNING - 1 }),
      ),
      morning(),
    )
    .await,
  );

  assert!(why.contains("never sent at once"), "{why}");
  assert_eq!(record(&asked).service.len(), 2, "a past time reached no route at all");

  // A draft holding no recipient is the service's own refusal.
  let why = refusal_text(
    &answer(
      &call(
        &root,
        "mail_send",
        "u60",
        json!({ "accountName": "box", "draftId": "empty", "revision": REVISION }),
      ),
      morning(),
    )
    .await,
  );

  assert!(why.contains("the mail service answered 422 no-recipients"), "{why}");
}

#[tokio::test]
async fn a_send_names_the_revision_that_was_read_and_says_what_changed() {
  let (asked, root) = stand_ins("revision", Turn::Own).await;
  let read = answer(
    &call(&root, "mail_draft_read", "u60", json!({ "accountName": "box", "draftId": "d1" })),
    morning(),
  )
  .await;

  assert_eq!(read["structuredContent"]["revision"], json!(REVISION), "{read}");
  assert_eq!(read["structuredContent"]["body"], json!(""), "no HTML unless asked");
  assert_eq!(read["structuredContent"]["text"], json!("the body the draft is written in"));

  let said = lines(&read);

  assert!(said.contains(REVISION) && said.contains("the body the draft is written in"), "{said}");
  assert!(
    said.contains("image1.png image/png (2048 bytes); image2.gif image/gif (43 bytes)"),
    "whoever lets the mail go reads every picture going with it: {said}"
  );

  let formatted = answer(
    &call(
      &root,
      "mail_draft_read",
      "u60",
      json!({ "accountName": "box", "draftId": "d1", "html": true }),
    ),
    morning(),
  )
  .await;

  assert_eq!(formatted["structuredContent"]["body"], json!("<p>the body the draft is written in</p>"));

  // Without the revision nothing is asked of the service.
  refusal_text(
    &answer(
      &call(&root, "mail_send", "u60", json!({ "accountName": "box", "draftId": "d1" })),
      morning(),
    )
    .await,
  );
  assert_eq!(record(&asked).service.len(), 2, "a send naming no revision reached no route");

  let why = refusal_text(
    &answer(
      &call(
        &root,
        "mail_send",
        "u60",
        json!({ "accountName": "box", "draftId": "moved", "revision": REVISION }),
      ),
      morning(),
    )
    .await,
  );

  assert!(why.contains("422 draft-changed") && why.contains("subject"), "{why}");
  assert!(why.contains("Next: read the draft again."), "{why}");
}

#[tokio::test]
async fn a_waiting_send_is_taken_back_and_one_already_gone_is_not() {
  let (asked, root) = stand_ins("taken-back", Turn::Own).await;
  let back = answer(
    &call(&root, "mail_send_cancel", "u60", json!({ "accountName": "box", "sendId": "s1" })),
    morning(),
  )
  .await;

  assert_eq!(back["isError"], json!(false), "{back}");
  assert_eq!(back["structuredContent"], Value::Null, "the route answers nothing of its own");
  assert_eq!(
    record(&asked).service.iter().map(|call| call.line.as_str()).collect::<Vec<_>>(),
    ["DELETE /accounts/box/sends/s1"],
  );

  let read = lines(&back);

  assert!(read.contains("The send s1 is taken back; it will not go."), "{read}");
  assert!(read.contains("drafts folder"), "the draft it leaves is named: {read}");

  let why = refusal_text(
    &answer(
      &call(&root, "mail_send_cancel", "u60", json!({ "accountName": "box", "sendId": "flown" })),
      morning(),
    )
    .await,
  );

  assert!(why.contains("the mail service answered 409 conflict"), "{why}");
}
