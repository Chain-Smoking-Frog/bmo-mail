//! The `mail_sent` entry (`docs/mail.md`, 「A person's sent mail, read on their own machine」), called as the tool
//! host calls the tool, against stand-ins of the receiver, agency, the node service, the page-token service and
//! Microsoft Graph served here: which machine the acting account reads Outlook on, the Outlook road and the Graph road in
//! their order, what each upstream is asked with which token, and the refusals. Whose account a call acts for,
//! and whose words its turn holds, is the tool's own reading (`crate::tool`) and is held there.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path as Segment, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bmo_mail::sent_mail::graph::SCOPES;
use bmo_mail::sent_mail::outlook::{FROM_VARIABLE, SHELL, TO_VARIABLE, declare};
use bmo_mail::settings::Upstream;
use bmo_mail::tool::answer;
use chrono::{DateTime, Utc};
use flate2::Compression;
use flate2::write::GzEncoder;
use receiver_client::ActingAccount;
use serde_json::{Value, json};

const AGENCY_TOKEN: &str = "agency-test-token";
const RECEIVER_TOKEN: &str = "receiver-test-token";
const NODE_TOKEN: &str = "node-caller-test-token";
const TOKENS_CALLER: &str = "tokens-caller-test-token";
const PAGE_TOKEN: &str = "page-test-token";

/// The first moment of 2026-11-20 in Asia/Seoul, the settings' default zone, and of the day after.
const DAY_FROM: i64 = 1_795_100_400_000;
const DAY_TO: i64 = 1_795_186_800_000;

/// What the Outlook read on the node answers.
#[derive(Clone)]
enum Outlook {
  /// The read ran and printed this answer, packed as the script packs it.
  Answers(Value),
  /// The read ended with this code and this line on standard error.
  Fails(i64, &'static str),
}

/// What the page token road answers.
#[derive(Clone)]
enum Tokens {
  Hands,
  Refuses(StatusCode, &'static str),
}

/// The stand-in's script and what it was asked.
struct Upstreams {
  outlook: Outlook,
  tokens: Tokens,
  /// Each supervisor name the receiver was asked to act as, with the token it was asked with, in order.
  acting: Vec<(String, String)>,
  /// The node each account chose for Outlook in its settings, the receiver's answer to its account route.
  outlook_nodes: Vec<(&'static str, &'static str)>,
  /// Each account the receiver was asked the chosen account of, with the service and the token it was asked with.
  chosen: Vec<(String, String, String)>,
  runs: Vec<(String, Value, String)>,
  page_tokens: Vec<(Value, String)>,
  graph_pages: Vec<(Option<String>, String)>,
}

type Shared = Arc<Mutex<Upstreams>>;

fn bearer(headers: &HeaderMap) -> String {
  headers
    .get("authorization")
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .unwrap_or_default()
    .to_owned()
}

fn refused(status: StatusCode, code: &str) -> Response {
  (status, axum::Json(json!({ "code": code, "error": format!("{code} by the stand-in") }))).into_response()
}

fn packed(answer: &Value) -> String {
  let mut gzip = GzEncoder::new(Vec::new(), Compression::default());

  gzip.write_all(answer.to_string().as_bytes()).expect("the answer is packed");
  STANDARD.encode(gzip.finish().expect("the answer is packed"))
}

/// The receiver's acting account route: the account each supervisor acts as, and the refusals of the ones
/// that stand for no account of their own.
async fn acting_account(
  State(upstreams): State<Shared>,
  headers: HeaderMap,
  Query(query): Query<Vec<(String, String)>>,
) -> Response {
  if bearer(&headers) != RECEIVER_TOKEN {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }
  let supervisor = query
    .iter()
    .find(|(name, _)| name == "supervisor")
    .map(|(_, value)| value.clone())
    .unwrap_or_default();

  upstreams
    .lock()
    .expect("the stand-in's record opens")
    .acting
    .push((supervisor.clone(), bearer(&headers)));

  let acts_as = |account: i64| {
    axum::Json(ActingAccount {
      supervisor: Some(supervisor.clone()),
      account,
      administrator: false,
      personal_round: Some(true),
      folders: None,
    })
    .into_response()
  };

  match supervisor.as_str() {
    "u60" => acts_as(60),
    "u61" => acts_as(61),
    "u4" => acts_as(4),
    // The platform's own BMO: registered, but with no owner account of its own.
    "bmo" => refused(StatusCode::CONFLICT, "no-owner-account"),
    // A supervisor agency files under an organisation unit instead of an account.
    "unit-12" => refused(StatusCode::CONFLICT, "units-supervisor"),
    _ => refused(StatusCode::NOT_FOUND, "unknown-supervisor"),
  }
}

/// The receiver's chat account route: the node an account chose for a service, or 404 where it chose none.
async fn chat_account(
  State(upstreams): State<Shared>,
  headers: HeaderMap,
  Segment(account): Segment<String>,
  Query(query): Query<Vec<(String, String)>>,
) -> Response {
  if bearer(&headers) != RECEIVER_TOKEN {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }
  let via = query
    .iter()
    .find(|(name, _)| name == "via")
    .map(|(_, value)| value.clone())
    .unwrap_or_default();
  let mut upstreams = upstreams.lock().expect("the stand-in's record opens");

  upstreams.chosen.push((account.clone(), via.clone(), bearer(&headers)));
  let chosen = upstreams.outlook_nodes.iter().find(|(owner, _)| *owner == account && via == "outlook");

  match chosen {
    Some((_, node)) => axum::Json(json!({
      "accountId": account, "mode": "node", "handle": "", "node": node, "rooms": [],
    }))
    .into_response(),
    None => refused(StatusCode::NOT_FOUND, "not-found"),
  }
}

async fn person_nodes(headers: HeaderMap) -> Response {
  if bearer(&headers) != AGENCY_TOKEN {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  axum::Json(json!({ "items": [
    { "ownerAccount": "61", "node": "u4", "coOwned": true, "own": false, "default": false, "setAt": 1 },
    { "ownerAccount": "4", "node": "host", "coOwned": false, "own": true, "default": false, "setAt": 1 },
    { "ownerAccount": "4", "node": "u4", "coOwned": true, "own": false, "default": true, "setAt": 2 },
    { "ownerAccount": "60", "node": "office", "coOwned": true, "own": false, "default": false, "setAt": 2 },
    { "ownerAccount": "60", "node": "u60", "coOwned": false, "own": true, "default": false, "setAt": 1 },
  ] }))
  .into_response()
}

async fn run(
  State(upstreams): State<Shared>,
  headers: HeaderMap,
  Segment(node): Segment<String>,
  axum::Json(body): axum::Json<Value>,
) -> Response {
  let mut upstreams = upstreams.lock().expect("the stand-in's record opens");

  upstreams.runs.push((node, body, bearer(&headers)));
  match upstreams.outlook.clone() {
    Outlook::Answers(answer) => axum::Json(json!({
      "node": "u60", "shell": "powershell", "exitCode": 0, "signal": null,
      "stdout": packed(&answer), "stderr": "", "stdoutCut": false, "stderrCut": false,
    }))
    .into_response(),
    Outlook::Fails(code, line) => axum::Json(json!({
      "node": "u60", "shell": "powershell", "exitCode": code, "signal": null,
      "stdout": "", "stderr": format!("At line:1\n{line}\n"), "stdoutCut": false, "stderrCut": false,
    }))
    .into_response(),
  }
}

async fn page_token(
  State(upstreams): State<Shared>,
  headers: HeaderMap,
  axum::Json(body): axum::Json<Value>,
) -> Response {
  let mut upstreams = upstreams.lock().expect("the stand-in's record opens");

  upstreams.page_tokens.push((body, bearer(&headers)));
  match upstreams.tokens {
    Tokens::Hands => axum::Json(json!({
      "token": PAGE_TOKEN, "scopes": "Mail.ReadWrite Calendars.Read", "expiresAt": 1, "node": "u60",
    }))
    .into_response(),
    Tokens::Refuses(status, code) => refused(status, code),
  }
}

async fn graph_messages(
  State((upstreams, address)): State<(Shared, String)>,
  headers: HeaderMap,
  Query(query): Query<Vec<(String, String)>>,
) -> Response {
  let filter = query.iter().find(|(key, _)| key == "$filter").map(|(_, value)| value.clone());
  let second = query.iter().any(|(key, value)| key == "page" && value == "2");

  upstreams
    .lock()
    .expect("the stand-in's record opens")
    .graph_pages
    .push((filter, bearer(&headers)));
  if second {
    return axum::Json(json!({ "value": [{
      "subject": null,
      "sentDateTime": "2026-11-20T00:10:00Z",
      "toRecipients": [{ "emailAddress": { "address": "lead@example.com" } }],
    }] }))
    .into_response();
  }

  axum::Json(json!({
    "value": [{
      "subject": "Weekly plan",
      "sentDateTime": "2026-11-20T03:00:00Z",
      "toRecipients": [{ "emailAddress": { "name": "Team", "address": "team@example.com" } }],
      "ccRecipients": [{ "emailAddress": { "name": "Lead", "address": "lead@example.com" } }],
      "bccRecipients": [{ "emailAddress": { "name": "Archive", "address": "archive@example.com" } }],
    }],
    "@odata.nextLink": format!("{address}/v1.0/me/mailFolders/sentitems/messages?page=2"),
  }))
  .into_response()
}

/// The stand-in served on a free port of this machine, with a data root whose settings name it for every
/// upstream; the server ends with the test's runtime.
async fn stand_in(name: &str, outlook: Outlook, tokens: Tokens) -> (Shared, PathBuf) {
  let upstreams = Arc::new(Mutex::new(Upstreams {
    outlook,
    tokens,
    acting: Vec::new(),
    outlook_nodes: Vec::new(),
    chosen: Vec::new(),
    runs: Vec::new(),
    page_tokens: Vec::new(),
    graph_pages: Vec::new(),
  }));
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port reads"));
  let graph = Router::new()
    .route("/v1.0/me/mailFolders/sentitems/messages", get(graph_messages))
    .with_state((Arc::clone(&upstreams), address.clone()));
  let router = Router::new()
    .route("/acting-account", get(acting_account))
    .route("/person-nodes", get(person_nodes))
    .route("/chat/accounts/{account}", get(chat_account))
    .route("/nodes/{node}/runs", post(run))
    .route("/page-tokens", post(page_token))
    .with_state(Arc::clone(&upstreams))
    .merge(graph);

  tokio::spawn(async move { axum::serve(listener, router).await });

  (upstreams, data_root(name, &address))
}

fn data_root(name: &str, address: &str) -> PathBuf {
  let root = std::env::temp_dir().join(format!("bmo-mail-sent-{}-{name}", std::process::id()));
  let env = root.join("env");
  let _ = std::fs::remove_dir_all(&root);

  std::fs::create_dir_all(&env).expect("the data root is made");
  for (file, token) in [
    ("agency.token", AGENCY_TOKEN),
    ("receiver.token", RECEIVER_TOKEN),
    ("node.token", NODE_TOKEN),
    ("tokens.token", TOKENS_CALLER),
  ] {
    std::fs::write(env.join(file), format!("{token}\n")).expect("a token file is written");
  }
  std::fs::write(
    env.join("mail.toml"),
    format!(
      "[agency]\naddress = \"{address}\"\ntoken_file = \"agency.token\"\n\
       [receiver]\naddress = \"{address}\"\ntoken_file = \"receiver.token\"\n\
       [node]\naddress = \"{address}\"\ntoken_file = \"node.token\"\n\
       [page_tokens]\naddress = \"{address}\"\ntoken_file = \"tokens.token\"\n\
       [graph]\naddress = \"{address}/v1.0\"\n"
    ),
  )
  .expect("the settings are written");

  root
}

/// A call as the tool host hands it, for the session `holder` holds.
fn call(root: &Path, holder: &str, arguments: Value) -> String {
  json!({
    "protocol": 1,
    "kind": "call",
    "entry": "bmo/mail_sent",
    "arguments": arguments,
    "session": {
      "holderName": holder, "namespaces": ["bmo"], "capabilities": ["room.tools"], "grants": [],
      "variables": { "BMO_DATA_DIR": root.to_string_lossy() }, "createdAt": 1,
    },
  })
  .to_string()
}

/// 09:30 on 2026-11-20 in Asia/Seoul.
fn morning() -> DateTime<Utc> {
  DateTime::from_timestamp_millis(DAY_FROM + 9 * 3_600_000 + 1_800_000).expect("the moment reads")
}

fn refusal_text(result: &Value) -> String {
  assert_eq!(result["isError"], json!(true), "a refusal: {result}");

  result["content"][0]["text"].as_str().expect("the refusal says why").to_owned()
}

#[tokio::test]
async fn the_outlook_road_reads_the_callers_own_persons_day_on_their_node() {
  let messages = json!([
    { "subject": "Second", "sentAt": DAY_FROM + 7_200_000, "recipients": [
      { "name": "Team", "address": "team@example.com", "kind": "to" },
    ] },
    { "subject": "First", "sentAt": DAY_FROM + 3_600_000, "recipients": [
      { "name": "Lead", "address": "lead@example.com", "kind": "cc" },
    ] },
  ]);
  let (upstreams, root) = stand_in(
    "outlook",
    Outlook::Answers(json!({ "standing": true, "messages": messages })),
    Tokens::Hands,
  )
  .await;

  let result = answer(&call(&root, "u60", json!({})), morning()).await;

  assert_eq!(result["isError"], json!(false), "{result}");
  let sent = &result["structuredContent"];
  assert_eq!(sent["day"], json!("2026-11-20"));
  assert_eq!(sent["road"], json!("outlook"));
  assert_eq!(sent["node"], json!("u60"));
  let subjects: Vec<&Value> =
    sent["messages"].as_array().expect("messages").iter().map(|m| &m["subject"]).collect();
  assert_eq!(subjects, [&json!("First"), &json!("Second")], "in the order they were sent");
  let reading = result["content"][0]["text"].as_str().expect("a reading");
  assert!(reading.contains("01:00 First (cc: Lead <lead@example.com>)"), "{reading}");

  let upstreams = upstreams.lock().expect("the stand-in's record opens");
  assert_eq!(
    upstreams.acting,
    [("u60".to_owned(), RECEIVER_TOKEN.to_owned())],
    "the receiver is asked for the account the caller's own supervisor acts as"
  );
  let (node, body, token) = &upstreams.runs[0];
  assert_eq!((node.as_str(), token.as_str()), ("u60", NODE_TOKEN));
  assert_eq!(body["account"], json!("60"));
  assert_eq!(body["shell"], json!(SHELL));
  assert_eq!(body["env"][FROM_VARIABLE], json!(DAY_FROM.to_string()));
  assert_eq!(body["env"][TO_VARIABLE], json!(DAY_TO.to_string()));
  assert!(upstreams.page_tokens.is_empty(), "the Graph road is not asked while Outlook stands");
}

#[tokio::test]
async fn the_graph_road_reads_with_the_page_token_where_outlook_does_not_stand() {
  let (upstreams, root) = stand_in(
    "graph",
    Outlook::Answers(json!({ "standing": false, "reason": "no Outlook is running" })),
    Tokens::Hands,
  )
  .await;

  let result = answer(&call(&root, "u60", json!({ "day": "2026-11-20" })), morning()).await;

  assert_eq!(result["isError"], json!(false), "{result}");
  assert_eq!(
    result["structuredContent"],
    json!({ "day": "2026-11-20", "road": "graph", "node": "u60", "messages": [
      { "subject": "", "sentAt": DAY_FROM + 33_000_000, "recipients": [
        { "name": "", "address": "lead@example.com", "kind": "to" },
      ] },
      { "subject": "Weekly plan", "sentAt": DAY_FROM + 43_200_000, "recipients": [
        { "name": "Team", "address": "team@example.com", "kind": "to" },
        { "name": "Lead", "address": "lead@example.com", "kind": "cc" },
        { "name": "Archive", "address": "archive@example.com", "kind": "bcc" },
      ] },
    ] })
  );

  let upstreams = upstreams.lock().expect("the stand-in's record opens");
  assert_eq!(
    upstreams.page_tokens,
    [(json!({ "account": 60, "scopes": SCOPES }), TOKENS_CALLER.to_owned())]
  );
  assert_eq!(
    upstreams.graph_pages,
    [
      (
        Some("sentDateTime ge 2026-11-19T15:00:00Z and sentDateTime lt 2026-11-20T15:00:00Z".to_owned()),
        PAGE_TOKEN.to_owned()
      ),
      (None, PAGE_TOKEN.to_owned()),
    ]
  );
}

#[tokio::test]
async fn an_account_that_chose_no_node_and_owns_no_machine_is_refused_before_any_road() {
  let (upstreams, root) =
    stand_in("unchosen", Outlook::Answers(json!({ "standing": true })), Tokens::Hands).await;

  let why = refusal_text(&answer(&call(&root, "u61", json!({})), morning()).await);

  assert!(
    why.contains("the account 61 chose no node for Outlook and has no machine of its own"),
    "{why}"
  );
  let upstreams = upstreams.lock().expect("the stand-in's record opens");
  assert!(upstreams.runs.is_empty() && upstreams.page_tokens.is_empty(), "no road is tried");
}

#[tokio::test]
async fn a_person_reads_outlook_on_the_node_he_chose_for_it_not_where_his_runs_are_placed() {
  let (upstreams, root) = stand_in(
    "chosen",
    Outlook::Answers(json!({ "standing": false, "reason": "no Outlook is running" })),
    Tokens::Hands,
  )
  .await;
  upstreams.lock().expect("the stand-in's record opens").outlook_nodes.push(("4", "desk"));

  let result = answer(&call(&root, "u4", json!({})), morning()).await;

  assert_eq!(result["structuredContent"]["node"], json!("desk"), "{result}");
  let upstreams = upstreams.lock().expect("the stand-in's record opens");
  assert_eq!(
    upstreams.chosen,
    [("4".to_owned(), "outlook".to_owned(), RECEIVER_TOKEN.to_owned())],
    "the receiver is asked for his Outlook choice"
  );
  let (node, body, _) = &upstreams.runs[0];
  assert_eq!(
    (node.as_str(), &body["account"]),
    ("desk", &json!("4")),
    "his Outlook node stands before the node his runs are placed on and his own machine"
  );
  assert_eq!(upstreams.page_tokens[0].0["account"], json!(4), "the page token names the same account");
}

#[tokio::test]
async fn a_person_who_chose_no_node_for_outlook_reads_on_his_own_machine_not_his_run_default() {
  let (upstreams, root) = stand_in(
    "own",
    Outlook::Answers(json!({ "standing": false, "reason": "no Outlook is running" })),
    Tokens::Hands,
  )
  .await;

  let result = answer(&call(&root, "u4", json!({})), morning()).await;

  assert_eq!(result["structuredContent"]["node"], json!("host"), "{result}");
  let upstreams = upstreams.lock().expect("the stand-in's record opens");
  assert_eq!(upstreams.runs[0].0, "host", "the co-owned node his runs default to plays no part");
}

#[tokio::test]
async fn a_supervisor_with_no_owner_account_of_its_own_is_refused() {
  let (upstreams, root) =
    stand_in("no-account", Outlook::Answers(json!({ "standing": true })), Tokens::Hands).await;

  let why = refusal_text(&answer(&call(&root, "bmo", json!({})), morning()).await);

  assert!(why.contains("bmo has no account of its own to act as"), "{why}");
  assert!(why.contains("no-owner-account"), "{why}");
  let upstreams = upstreams.lock().expect("the stand-in's record opens");
  assert_eq!(upstreams.acting, [("bmo".to_owned(), RECEIVER_TOKEN.to_owned())]);
  assert!(
    upstreams.runs.is_empty() && upstreams.page_tokens.is_empty(),
    "no account, so no reading"
  );
}

#[tokio::test]
async fn a_supervisor_filed_under_an_organisation_unit_is_refused() {
  let (upstreams, root) =
    stand_in("units", Outlook::Answers(json!({ "standing": true })), Tokens::Hands).await;

  let why = refusal_text(&answer(&call(&root, "unit-12", json!({})), morning()).await);

  assert!(why.contains("unit-12 has no account of its own to act as"), "{why}");
  assert!(why.contains("units-supervisor"), "{why}");
  let upstreams = upstreams.lock().expect("the stand-in's record opens");
  assert!(
    upstreams.runs.is_empty() && upstreams.page_tokens.is_empty(),
    "a unit stands for no person"
  );
}

#[tokio::test]
async fn a_caller_the_receiver_knows_no_supervisor_of_is_refused() {
  let (upstreams, root) =
    stand_in("unknown", Outlook::Answers(json!({ "standing": true })), Tokens::Hands).await;

  let why = refusal_text(&answer(&call(&root, "actor-01", json!({})), morning()).await);

  assert!(why.contains("actor-01 has no account of its own to act as"), "{why}");
  assert!(why.contains("unknown-supervisor"), "{why}");
  let upstreams = upstreams.lock().expect("the stand-in's record opens");
  assert!(
    upstreams.runs.is_empty() && upstreams.page_tokens.is_empty(),
    "no account, so no reading"
  );
}

#[tokio::test]
async fn where_neither_road_stands_the_refusal_names_each_reason() {
  let (_, root) = stand_in(
    "neither",
    Outlook::Fails(1, "Exception calling GetActiveObject"),
    Tokens::Refuses(StatusCode::SERVICE_UNAVAILABLE, "not-ready"),
  )
  .await;

  let why = refusal_text(&answer(&call(&root, "u60", json!({})), morning()).await);

  assert!(
    why.contains("Outlook: the read on u60 ended with 1: Exception calling GetActiveObject"),
    "{why}"
  );
  assert!(why.contains("Graph: page-token service answered 503 not-ready"), "{why}");
}

#[tokio::test]
async fn a_day_that_is_not_a_date_is_refused() {
  let (_, root) = stand_in("bad-day", Outlook::Answers(json!({ "standing": true })), Tokens::Hands).await;

  let why = refusal_text(&answer(&call(&root, "u60", json!({ "day": "20 November" })), morning()).await);

  assert!(why.contains("the day 20 November is not a date"), "{why}");
}

#[tokio::test]
async fn outlook_is_declared_to_the_account_service_as_a_service_read_on_a_node() {
  let declared: Arc<Mutex<Vec<(String, Value, String)>>> = Arc::default();
  let kept = Arc::clone(&declared);
  let router = Router::new().route(
    "/node-services/{key}",
    put(
      move |headers: HeaderMap, Segment(key): Segment<String>, axum::Json(body): axum::Json<Value>| {
        let kept = Arc::clone(&kept);
        async move {
          kept.lock().expect("the record opens").push((key, body.clone(), bearer(&headers)));
          axum::Json(body)
        }
      },
    ),
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port reads"));

  tokio::spawn(async move { axum::serve(listener, router).await });
  declare(
    Upstream {
      address,
      token: "account-test-token".to_owned(),
      token_file: None,
    },
    None,
  )
  .await;

  let declared = declared.lock().expect("the record opens");
  let (key, body, token) = &declared[0];
  assert_eq!((key.as_str(), token.as_str()), ("outlook", "account-test-token"));
  assert_eq!((&body["key"], &body["label"]), (&json!("outlook"), &json!("Outlook")));
  assert!(
    body["nodeProbe"]["powershell"]
      .as_str()
      .is_some_and(|probe| probe.contains("Outlook.Application"))
      && body["nodeProbe"]["missing"] == json!("classic Outlook"),
    "a node is asked whether classic Outlook is registered there: {body}"
  );
}
