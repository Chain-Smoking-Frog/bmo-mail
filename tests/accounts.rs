//! The accounts (`docs/mail.md`, 「Accounts and credentials」, 「Who reaches what」; `docs/api.md`, 「Accounts」):
//! their routes, a person reaching the accounts the account service answers they hold a relation on and no
//! other, their secrets sealed at rest, and each owner relation written once.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bmo_mail::accounts::{Account, Keeping};
use bmo_mail::client::{ClientFailure, MailClient};
use bmo_mail::http::{Standing, router};
use bmo_mail::relations::account_object;
use bmo_mail::secrets::{Secrets, SecretsError};
use bmo_mail::servers::{ServerDraft, ServerFields, keep, own_holder};
use bmo_mail::settings::Settings;
use bmo_mail::store::Store;
use bmo_mail::wire::{
  AccountPatch, EventQuery, Fields, ListQuery, NewAccount, NewAuthorization, NewServer, Protocol, Security,
};
use bmo_mail::wording::Wording;

use crate::relations::{Relations, stand_in};

const TOKEN: &str = "test-token";
const OWNER: &str = "11";
const OTHER: &str = "12";
const KEY: [u8; 32] = [7; 32];

/// Chooses the one crypto provider every TLS client of the service runs on, as the binary does at start.
fn provider() {
  let _ = tokio_rustls::rustls::crypto::ring::default_provider().install_default();
}

/// A scratch folder of its own, taken down where one stands: `pub` for the other test modules that boot a
/// service of their own beside these routes.
pub fn scratch(name: &str) -> PathBuf {
  provider();

  let folder = std::env::temp_dir().join(format!("bmo-mail-accounts-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// The settings of a service in `folder`: its token, and the given keys besides, as the environment sets them.
fn settings(folder: &Path, keys: &[(&str, String)]) -> Settings {
  let mut environment = HashMap::from([("BMO_MAIL_SERVER__TOKEN".to_owned(), TOKEN.to_owned())]);

  environment.extend(keys.iter().map(|(key, value)| ((*key).to_owned(), value.clone())));

  Settings::read(folder, Some(environment)).expect("the settings read")
}

/// A port on this machine nothing listens on, so a sign-in there is refused at once.
fn closed_port() -> u16 {
  let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port is taken");

  listener.local_addr().expect("the port is known").port()
}

fn fields(pairs: &[(&str, &str)]) -> Fields {
  pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

/// A server of a protocol on this machine, plain, at a port nothing listens on.
fn unanswered(protocol: Protocol) -> NewServer {
  NewServer {
    link: None,
    protocol,
    name: None,
    host: "127.0.0.1".to_owned(),
    port: Some(closed_port()),
    security: Some(Security::None),
    tls_name: None,
    auth: None,
  }
}

/// An owner's own IMAP and submission servers that do not answer, kept in the store: their ids.
async fn unanswered_servers(standing: &Standing, owner: &str) -> (i64, i64) {
  let mut connection = standing.store.pool().acquire().await.expect("a connection");
  let kept = |protocol: Protocol| {
    let server = unanswered(protocol);

    ServerDraft::checked(
      protocol,
      ServerFields {
        host: Some(server.host),
        port: server.port,
        security: server.security,
        ..ServerFields::default()
      },
    )
    .expect("the server's settings check")
  };
  let (imap, smtp) = (kept(Protocol::Imap), kept(Protocol::Smtp));
  let holder = own_holder(owner);

  (
    keep(&mut connection, &holder, &imap).await.expect("the IMAP server is kept"),
    keep(&mut connection, &holder, &smtp).await.expect("the submission server is kept"),
  )
}

/// A service answering on a port of its own, its standing, and the relations its stand-in account service holds:
/// `pub` for the other test modules that read these very routes from behind their own caller.
pub async fn service(folder: &Path, sealing: bool) -> (Arc<Standing>, String, Relations) {
  let (relations, keys) = stand_in().await;
  let settings = settings(folder, &keys);
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let wording = Wording::load(&settings).expect("the words load");
  let secrets = sealing.then(|| Secrets::new(&KEY));
  let standing = Arc::new(Standing::new(settings, store, wording, secrets));
  let app = router(Arc::clone(&standing)).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the service listens");
  let address = format!("http://{}", listener.local_addr().expect("the address is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  (standing, address, relations)
}

/// The status and code a refused call answered.
fn refused(failure: ClientFailure) -> (u16, String) {
  match failure {
    ClientFailure::Answered { status, answer, .. } => {
      (status, answer.map(|one| one.code).unwrap_or_default())
    }
    other => panic!("the call was not answered: {other}"),
  }
}

/// An account kept in the store under an owner key, the person it names written its owner on the account
/// service, its servers standing at ports that answer nothing: `pub` for the other test modules, which need a
/// person's own account without signing in anywhere.
pub async fn keep_account(standing: &Standing, owner: &str, name: &str) -> Account {
  let (incoming, outgoing) = unanswered_servers(standing, owner).await;
  let kept = standing
    .accounts
    .add(
      owner,
      &Keeping {
        name: name.to_owned(),
        kind: "imap-smtp".to_owned(),
        address: format!("{name}@example.com"),
        settings: Fields::new(),
        secrets: fields(&[("password", "not-a-real-one")]),
        incoming_server: Some(incoming),
        outgoing_server: Some(outgoing),
      },
    )
    .await
    .expect("the account is kept");

  standing
    .relations
    .own(owner, &account_object(kept.id))
    .await
    .expect("the owner relation is written");
  standing.accounts.related(kept.id, owner).await.expect("the relation is recorded");

  kept
}

#[test]
fn a_secret_opens_for_its_own_account_under_its_own_key_alone() {
  let secrets = Secrets::new(&KEY);
  let sealed = secrets.seal(7, b"the password").expect("the secret seals");

  assert!(!sealed.windows(12).any(|window| window == b"the password"));
  assert_eq!(secrets.open(7, &sealed).expect("the secret opens"), b"the password");
  assert_eq!(secrets.open(8, &sealed), Err(SecretsError::Open));
  assert_eq!(Secrets::new(&[9; 32]).open(7, &sealed), Err(SecretsError::Open));
  assert_ne!(secrets.seal(7, b"the password").expect("the secret seals again"), sealed);

  let text = base64_of(&KEY);

  assert!(Secrets::from_text(&format!("{text}\n"), "key").is_ok());
  assert!(matches!(Secrets::from_text("c2hvcnQ=", "key"), Err(SecretsError::Shape(_))));
}

fn base64_of(bytes: &[u8]) -> String {
  use base64::Engine as _;

  base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[tokio::test]
async fn the_routes_add_change_and_remove_an_owners_accounts() {
  let folder = scratch("routes");
  let (standing, address, relations) = service(&folder, true).await;
  let anybody = MailClient::new(&address, TOKEN);
  let one = MailClient::new(&address, TOKEN).acting_for(OWNER);
  let kinds = one.account_kinds().await.expect("the kinds answer");

  assert_eq!(
    kinds.items.iter().map(|kind| kind.name.as_str()).collect::<Vec<_>>(),
    ["imap-smtp", "pop3-smtp"]
  );
  assert_eq!(
    refused(anybody.accounts(&ListQuery::default()).await.unwrap_err()),
    (403, "forbidden".into())
  );

  let imap = one.create_server(&unanswered(Protocol::Imap)).await.expect("the IMAP server is kept");
  let smtp = one
    .create_server(&unanswered(Protocol::Smtp))
    .await
    .expect("the submission server is kept");
  let adding = |kind: &str| NewAccount {
    kind: kind.to_owned(),
    name: "first".to_owned(),
    address: Some("first@example.com".to_owned()),
    incoming_server: Some(imap.id),
    outgoing_server: Some(smtp.id),
    settings: None,
    secrets: Some(fields(&[("password", "not-a-real-one")])),
    authorization: None,
  };

  assert_eq!(
    refused(one.create_account(&adding("gmail")).await.unwrap_err()),
    (422, "unknown-kind".into())
  );
  assert_eq!(
    refused(one.create_account(&adding("imap-smtp")).await.unwrap_err()),
    (422, "sign-in-failed".into())
  );

  let mut no_password = adding("imap-smtp");

  no_password.secrets = None;
  assert_eq!(
    refused(one.create_account(&no_password).await.unwrap_err()),
    (400, "bad-request".into())
  );

  keep_account(&standing, OWNER, "first").await;
  assert_eq!(
    refused(one.create_account(&adding("imap-smtp")).await.unwrap_err()),
    (409, "conflict".into())
  );

  let asked = |kind: &str| NewAuthorization {
    kind: kind.to_owned(),
    return_to: "https://console.example.com/mail".to_owned(),
  };

  assert_eq!(
    refused(one.create_authorization(&asked("imap-smtp")).await.unwrap_err()),
    (422, "no-authorization".into())
  );
  assert_eq!(
    refused(one.create_authorization(&asked("graph")).await.unwrap_err()),
    (422, "unknown-kind".into())
  );

  keep_account(&standing, OWNER, "second").await;

  let listed = one.accounts(&ListQuery::default()).await.expect("the accounts answer");

  assert_eq!(
    listed.items.iter().map(|one| (one.name.as_str(), one.position)).collect::<Vec<_>>(),
    [("first", 1), ("second", 2)]
  );
  assert!(listed.items.iter().all(|one| !one.reachable && one.kind == "imap-smtp"));
  assert!(listed.items.iter().all(|one| !one.settings.contains_key("password")));

  let renamed = one
    .change_account(
      "second",
      &AccountPatch {
        name: Some("Renamed".to_owned()),
        position: Some(1),
        ..AccountPatch::default()
      },
    )
    .await
    .expect("the account changes");

  assert_eq!((renamed.name.as_str(), renamed.position), ("renamed", 1));
  assert_eq!(
    refused(
      one
        .change_account(
          "renamed",
          &AccountPatch {
            name: Some("first".to_owned()),
            ..AccountPatch::default()
          }
        )
        .await
        .unwrap_err()
    ),
    (409, "conflict".into())
  );
  assert_eq!(
    refused(
      one
        .change_account(
          "renamed",
          &AccountPatch {
            secrets: Some(fields(&[("password", "another")])),
            ..AccountPatch::default()
          }
        )
        .await
        .unwrap_err()
    ),
    (422, "sign-in-failed".into())
  );

  one.delete_account("first").await.expect("the account goes");

  let left = one.accounts(&ListQuery::default()).await.expect("the accounts answer");

  assert_eq!(
    left.items.iter().map(|one| (one.name.as_str(), one.position)).collect::<Vec<_>>(),
    [("renamed", 1)]
  );

  let events = one.events(&EventQuery::default()).await.expect("the events answer");
  let kinds: Vec<&str> = events.items.iter().map(|event| event.kind.as_str()).collect();

  assert!(kinds.contains(&"account.changed") && kinds.contains(&"account.deleted"));

  // The account that went keeps its relation while its events stand in the window, and loses it after.
  let gone = account_object(1);
  let owner_of = vec![(format!("user:{OWNER}"), "owner".to_owned())];

  assert_eq!(relations.lock().unwrap().on(&gone), owner_of);
  assert_eq!(standing.relations.sweep(standing.store.pool(), 0).await.unwrap(), 0);
  assert_eq!(standing.relations.sweep(standing.store.pool(), i64::MAX).await.unwrap(), 1);
  assert!(relations.lock().unwrap().on(&gone).is_empty());
}

#[tokio::test]
async fn one_owner_key_never_reaches_anothers_accounts() {
  let folder = scratch("owners");
  let (standing, address, _relations) = service(&folder, true).await;
  let one = MailClient::new(&address, TOKEN).acting_for(OWNER);
  let other = MailClient::new(&address, TOKEN).acting_for(OTHER);

  keep_account(&standing, OWNER, "shared").await;
  keep_account(&standing, OTHER, "shared").await;
  keep_account(&standing, OWNER, "own").await;

  let names = |page: bmo_mail::wire::Page<bmo_mail::wire::Account>| {
    page.items.into_iter().map(|one| one.name).collect::<Vec<_>>()
  };

  assert_eq!(names(one.accounts(&ListQuery::default()).await.unwrap()), ["shared", "own"]);
  assert_eq!(names(other.accounts(&ListQuery::default()).await.unwrap()), ["shared"]);
  assert_eq!(other.summary().await.unwrap().accounts.len(), 1);

  let not_found = (404, "not-found".to_owned());

  assert_eq!(refused(other.account_of("own").await.unwrap_err()), not_found);
  assert_eq!(refused(other.folders("own", &ListQuery::default()).await.unwrap_err()), not_found);
  assert_eq!(refused(other.labels("own", &ListQuery::default()).await.unwrap_err()), not_found);
  assert_eq!(refused(other.settings("own").await.unwrap_err()), not_found);
  assert_eq!(
    refused(
      other
        .change_account(
          "own",
          &AccountPatch {
            name: Some("taken".to_owned()),
            ..AccountPatch::default()
          }
        )
        .await
        .unwrap_err()
    ),
    not_found
  );
  assert_eq!(refused(other.delete_account("own").await.unwrap_err()), not_found);

  other.delete_account("shared").await.expect("the other owner's own account goes");

  assert_eq!(names(one.accounts(&ListQuery::default()).await.unwrap()), ["shared", "own"]);
  assert!(
    other
      .events(&EventQuery::default())
      .await
      .unwrap()
      .items
      .iter()
      .all(|event| { event.kind != "account.deleted" || event.data["name"] == "shared" })
  );
  assert!(one.events(&EventQuery::default()).await.unwrap().items.is_empty());
}

#[tokio::test]
async fn a_person_or_a_unit_given_an_account_reaches_it_and_only_its_owner_changes_it() {
  let folder = scratch("members");
  let (standing, address, relations) = service(&folder, true).await;
  let one = MailClient::new(&address, TOKEN).acting_for(OWNER);
  let other = MailClient::new(&address, TOKEN).acting_for(OTHER);
  let placed = MailClient::new(&address, TOKEN).acting_for("13");
  let nobody = MailClient::new(&address, TOKEN).acting_for("not-a-person");
  let given = keep_account(&standing, OWNER, "given").await;

  keep_account(&standing, OWNER, "kept").await;

  let names = |page: bmo_mail::wire::Page<bmo_mail::wire::Account>| {
    page.items.into_iter().map(|one| one.name).collect::<Vec<_>>()
  };

  assert!(names(other.accounts(&ListQuery::default()).await.unwrap()).is_empty());

  {
    let mut held = relations.lock().unwrap();

    held.grant(&format!("user:{OTHER}"), "member", &account_object(given.id));
    held.place("user:13", "unit:5");
    held.grant("unit:5", "member", &account_object(given.id));
  }

  assert_eq!(names(other.accounts(&ListQuery::default()).await.unwrap()), ["given"]);
  assert_eq!(names(placed.accounts(&ListQuery::default()).await.unwrap()), ["given"]);
  assert!(names(nobody.accounts(&ListQuery::default()).await.unwrap()).is_empty());
  assert_eq!(other.account_of("given").await.expect("a member reads the account").name, "given");
  assert_eq!(refused(other.account_of("kept").await.unwrap_err()), (404, "not-found".into()));

  let renaming = AccountPatch {
    name: Some("taken".to_owned()),
    ..AccountPatch::default()
  };

  assert_eq!(
    refused(other.change_account("given", &renaming).await.unwrap_err()),
    (403, "forbidden".into())
  );
  assert_eq!(refused(other.delete_account("given").await.unwrap_err()), (403, "forbidden".into()));

  one.change_account("given", &renaming).await.expect("the owner renames it");

  let seen = other.events(&EventQuery::default()).await.expect("the events answer");

  assert_eq!(
    seen.items.iter().map(|event| event.kind.as_str()).collect::<Vec<_>>(),
    ["account.changed"]
  );
  assert_eq!(names(placed.accounts(&ListQuery::default()).await.unwrap()), ["taken"]);
}

#[tokio::test]
async fn a_service_without_a_key_keeps_no_account() {
  let folder = scratch("unsealed");
  let (_standing, address, _relations) = service(&folder, false).await;
  let one = MailClient::new(&address, TOKEN).acting_for(OWNER);
  let adding = NewAccount {
    kind: "imap-smtp".to_owned(),
    name: "first".to_owned(),
    address: Some("first@example.com".to_owned()),
    incoming_server: Some(1),
    outgoing_server: Some(2),
    settings: None,
    secrets: Some(fields(&[("password", "not-a-real-one")])),
    authorization: None,
  };

  assert!(one.accounts(&ListQuery::default()).await.unwrap().items.is_empty());
  assert_eq!(refused(one.create_account(&adding).await.unwrap_err()), (503, "not-ready".into()));
}

#[tokio::test]
async fn an_account_without_its_kind_or_its_name_is_refused_naming_what_is_missing() {
  let folder = scratch("unnamed");
  let (_standing, address, _relations) = service(&folder, true).await;
  let one = MailClient::new(&address, TOKEN).acting_for(OWNER);
  let post = |body: serde_json::Value| {
    let address = address.clone();

    async move {
      let answer = reqwest::Client::new()
        .post(format!("{address}/accounts"))
        .bearer_auth(TOKEN)
        .header("Owner-Key", OWNER)
        .json(&body)
        .send()
        .await
        .expect("the service answers");
      let status = answer.status().as_u16();
      let said: bmo_mail::wire::WireError = answer.json().await.expect("the refusal is the common shape");

      (status, said)
    }
  };
  let by_password = serde_json::json!({
    "address": "tester@example.com",
    "incomingServer": 1,
    "outgoingServer": 2,
    "secrets": { "password": "not-a-real-one" },
  });
  let with = |key: &str, value: &str| {
    let mut body = by_password.clone();

    body[key] = serde_json::json!(value);
    body
  };

  let (status, said) = post(with("name", "tester")).await;

  assert_eq!((status, said.code.as_str()), (400, "bad-request"));
  assert!(said.error.contains("missing field `kind`"), "{}", said.error);

  let (status, said) = post(with("kind", "imap-smtp")).await;

  assert_eq!((status, said.code.as_str()), (400, "bad-request"));
  assert!(said.error.contains("missing field `name`"), "{}", said.error);

  let mut empty_kind = with("name", "tester");

  empty_kind["kind"] = serde_json::json!("");
  assert_eq!(post(empty_kind).await.1.code, "unknown-kind");

  let mut blank_name = with("kind", "imap-smtp");

  blank_name["name"] = serde_json::json!("  ");

  let (status, said) = post(blank_name).await;

  assert_eq!((status, said.code.as_str()), (400, "bad-request"));
  assert!(said.error.contains("an account's name"), "{}", said.error);
  assert!(one.accounts(&ListQuery::default()).await.unwrap().items.is_empty());
}

#[tokio::test]
async fn the_settling_pass_writes_each_owner_relation_once() {
  let folder = scratch("settling");
  let key_file = folder.join("mail-secrets.key");

  std::fs::write(&key_file, base64_of(&KEY)).expect("the key file is written");

  let (relations, keys) = stand_in().await;
  let read = settings(&folder, &keys);
  let store = Store::open(&read.store.path).await.expect("the store opens");
  let secrets = Secrets::read(&key_file).expect("the key file reads");
  let standing = Standing::new(read.clone(), store, Wording::load(&read).unwrap(), Some(secrets));
  let pool = standing.store.pool();
  let (incoming, outgoing) = unanswered_servers(&standing, OWNER).await;
  let kept = standing
    .accounts
    .add(
      OWNER,
      &Keeping {
        name: "first".to_owned(),
        kind: "imap-smtp".to_owned(),
        address: "first@example.com".to_owned(),
        settings: Fields::new(),
        secrets: fields(&[("password", "not-a-real-one")]),
        incoming_server: Some(incoming),
        outgoing_server: Some(outgoing),
      },
    )
    .await
    .expect("the account is kept");

  let sealed: Vec<u8> = sqlx::query_scalar("SELECT secret FROM accounts").fetch_one(pool).await.unwrap();

  assert!(!sealed.windows(14).any(|window| window == b"not-a-real-one"));

  let settled = standing.relations.settle(pool).await.expect("the relations settle");

  assert_eq!((settled.related, settled.unrelated), (3, 0));
  assert_eq!(
    relations.lock().unwrap().on(&account_object(kept.id)),
    [(format!("user:{OWNER}"), "owner".to_owned())]
  );
  assert_eq!(standing.relations.settle(pool).await.unwrap().related, 0);
}
