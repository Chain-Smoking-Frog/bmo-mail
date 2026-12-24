//! The members the routes answer and take (`docs/api.md`), in the common wire format: camelCase keys, times in
//! epoch milliseconds, a list as a page and a failure as its code and sentence. Each carries its JSON Schema,
//! which the OpenAPI document, the client and the MCP server's tools are written from.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::mail::{DraftKind, FolderRole, RuleAction, RuleCondition, RuleMatch};

/// A failure, in the common error shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WireError {
  /// The kebab-case code a caller matches on.
  pub code: String,
  /// The English sentence, for a log.
  pub error: String,
  /// Who may do what was refused, beside a refusal of what the caller may not do.
  #[serde(rename = "whoMay", default, skip_serializing_if = "Option::is_none")]
  pub who_may: Option<String>,
  /// The step the caller takes instead, beside a refusal of what the caller may not do.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub next: Option<String>,
}

/// A page of a list.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "{T}Page")]
pub struct Page<T> {
  pub items: Vec<T>,
  /// Whether anything stands past the last item.
  pub more: bool,
}

impl<T> Page<T> {
  /// A small list paged by position: the items past the position `after` names, at most `limit` of them.
  pub fn by_position(items: Vec<T>, position: impl Fn(&T) -> i64, query: &ListQuery) -> Self {
    let after = query.after.unwrap_or(0);
    let mut past = items.into_iter().filter(|item| position(item) > after).peekable();
    let limit = query.limit.map_or(usize::MAX, |limit| limit as usize);
    let items: Vec<T> = past.by_ref().take(limit).collect();
    let more = past.peek().is_some();

    Self { items, more }
  }
}

/// Readiness and version.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Health {
  pub ready: bool,
  /// Why the service is not ready; null while it is.
  pub reason: Option<String>,
  pub version: String,
}

/// One event of the stream.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Event {
  /// The event's number, which only grows.
  pub id: i64,
  /// The resource and its change: `message.created`.
  pub kind: String,
  pub at: i64,
  /// The member as a GET answers it, or its key alone for a deletion.
  pub data: serde_json::Value,
}

/// What a reader of the event stream asks.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventQuery {
  /// The kinds to read, comma-separated; every kind where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kinds: Option<String>,
  /// The number of the last event read; the events after it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// 1 to 1,000; 100 where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<u32>,
  /// One account's events.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_name: Option<String>,
}

/// A small list's paging: by the position of the last item read.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
  /// The position of the last item read; the items after it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// The most items the page holds; the whole list where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<u32>,
}

/// A kind's or an account's fields, by name, each a string.
pub type Fields = BTreeMap<String, String>;

/// How an account of a kind signs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SignIn {
  /// From the fields a person writes, a secret among them.
  Password,
  /// Through the provider's own page, which hands back the tokens kept as the account's secrets.
  Authorization,
}

/// What a field of a kind holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
  Text,
  /// A port, 1 to 65535.
  Port,
  /// Kept encrypted and never answered.
  Secret,
}

/// One field a person writes to add an account of a kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KindField {
  /// The key it stands under in an account's `settings`, or its `secrets` where it is secret.
  pub name: String,
  pub kind: FieldKind,
  pub required: bool,
}

/// A kind of account: the adapter that reaches its mailbox, as that adapter declares it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountKind {
  /// The adapter's name, which an account names its kind by.
  pub name: String,
  pub sign_in: SignIn,
  /// Whether its mailbox moves mail between folders: a move, spam and not spam, trash and deleting for good.
  /// The screen draws none of them for an account whose kind does not.
  pub moves: bool,
  /// The protocols of the servers an account of it is reached through; null for a kind that names none.
  pub servers: Option<KindServers>,
  /// What a person writes to add an account of it, in the order a form shows them.
  pub fields: Vec<KindField>,
}

/// The protocols of the servers a kind reaches its accounts through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KindServers {
  /// The incoming server's.
  pub incoming: Protocol,
  /// The outgoing server's.
  pub outgoing: Protocol,
}

/// What a mail server speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
  Imap,
  Pop3,
  Smtp,
}

/// Whether a server is read from or handed mail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
  Incoming,
  Outgoing,
}

/// How a connection to a server is secured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Security {
  /// TLS from the first byte.
  Tls,
  /// Upgraded with STARTTLS after the greeting.
  Starttls,
  /// A plain connection, for a stand-in server or a relay on the machine itself.
  None,
}

/// How a server is signed in to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ServerAuth {
  /// The account's login and password.
  Password,
  /// No sign-in, for an outgoing server that takes mail without one.
  None,
}

/// Who holds a server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ServerHolder {
  /// `own` for the owner's own, else the delegation chain's link: `platform` or `unit:<id>`.
  pub link: String,
  /// The company's or unit's name; null for the others.
  pub name: Option<String>,
}

/// A mail server accounts are reached through (`docs/api.md`, 「Servers」).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Server {
  pub id: i64,
  pub protocol: Protocol,
  pub direction: Direction,
  pub name: String,
  pub host: String,
  pub port: u16,
  pub security: Security,
  /// The name its certificate is checked against; null for the host.
  pub tls_name: Option<String>,
  pub auth: ServerAuth,
  pub holder: ServerHolder,
  /// Whether the owner may change and remove it now.
  pub may_change: bool,
  /// How many accounts stand on it, every owner's together.
  pub account_count: i64,
}

/// What a page of servers reads.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerQuery {
  /// The incoming or the outgoing servers alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub direction: Option<Direction>,
  /// A link of the delegation chain, `platform` or `unit:<id>`, whose servers are read; the servers the owner
  /// reaches where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub link: Option<String>,
}

/// A server to keep.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewServer {
  /// The link of the delegation chain that holds it, `platform` or `unit:<id>`; the owner's own where none is
  /// named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub link: Option<String>,
  pub protocol: Protocol,
  /// The host where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  pub host: String,
  /// The protocol's usual port for its security where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub port: Option<u16>,
  /// `tls` for an incoming server and `starttls` for an outgoing one where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub security: Option<Security>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tls_name: Option<String>,
  /// `password` where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub auth: Option<ServerAuth>,
}

/// A server's change; its protocol stays.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServerPatch {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub host: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub port: Option<u16>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub security: Option<Security>,
  /// An empty one checks the certificate against the host.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tls_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub auth: Option<ServerAuth>,
}

/// A connection test: a kept server, or the fields a form holds, with a login to sign in as where one is given.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewServerTest {
  /// A kept server; the fields below are read where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub server_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub protocol: Option<Protocol>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub host: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub port: Option<u16>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub security: Option<Security>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tls_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub login: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub password: Option<String>,
}

/// What a connection test came to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerTest {
  /// Whether a connection, its security and the server's greeting stood.
  pub reached: bool,
  /// Whether the server took the sign-in; null where no login and password were given.
  pub signed_in: Option<bool>,
  /// `unreachable` or `sign-in-failed`; null where nothing failed.
  pub failure: Option<String>,
}

/// One of the platform's outgoing servers, as the account service chooses the system mail's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OutgoingServer {
  pub id: i64,
  pub name: String,
  pub host: String,
  pub port: u16,
  pub security: Security,
  pub auth: ServerAuth,
}

/// The platform's outgoing servers.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct OutgoingServers {
  pub items: Vec<OutgoingServer>,
}

/// One mail of the platform's own, as the account service sends it (`docs/api.md`, 「System mail」).
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSystemMail {
  /// One of the platform's outgoing servers.
  pub server: i64,
  /// The sender's address.
  pub from: String,
  /// The name shown with it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub from_name: Option<String>,
  /// The address of a secret holding `USERNAME` and `PASSWORD`: a plain file name in the platform's space of the
  /// secret store, or `units/<unit>/<name>` in an organisation unit's own space; none for a server that takes
  /// mail without a sign-in.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secret: Option<String>,
  /// The one recipient's address.
  pub to: String,
  pub subject: String,
  pub text: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub html: Option<String>,
  /// What the mail is, a kebab-case word the log keeps.
  pub kind: String,
}

/// A system mail that went.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SystemMailSent {
  pub sent: bool,
  /// The `Message-ID` it went under, without angle brackets.
  pub message_id: String,
}

/// An account of the owner, as much of it as is answered: never its secrets.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Account {
  /// Unique among the owner's accounts: the key the routes name it by.
  pub name: String,
  /// The adapter's name.
  pub kind: String,
  pub address: String,
  /// Its place in its owner's list, from 1.
  pub position: i64,
  /// Its fields that are not secret.
  pub settings: Fields,
  /// The incoming server's id; null for a kind that names none.
  pub incoming_server: Option<i64>,
  /// The outgoing server's id; null for a kind that names none.
  pub outgoing_server: Option<i64>,
  /// The unread messages of its inbox.
  pub unread_count: u32,
  /// Whether its server answered; where it did not, the count is 0.
  pub reachable: bool,
}

/// The answer of a provider's page, which finishes adding an account by authorization.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuthorizationAnswer {
  /// The authorization's id.
  pub id: String,
  /// The query the provider sent the browser back with.
  pub answer: Fields,
}

/// An account to add: by password from its fields, or by an authorization's answer.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewAccount {
  /// The kind of account, one the service declares.
  pub kind: String,
  /// The name it is kept under among its owner's accounts.
  pub name: String,
  /// Required for a kind that signs in by password.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address: Option<String>,
  /// Required for a kind that names servers: a server the owner reaches.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub incoming_server: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outgoing_server: Option<i64>,
  /// Its fields that are not secret, by name.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub settings: Option<Fields>,
  /// Its secret fields, by name.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secrets: Option<Fields>,
  /// For a kind that signs in by authorization: the authorization and what the provider answered.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub authorization: Option<AuthorizationAnswer>,
}

/// An account's change.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountPatch {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub position: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub address: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub incoming_server: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outgoing_server: Option<i64>,
  /// Its fields that are not secret, replaced whole.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub settings: Option<Fields>,
  /// The secret fields to replace; the others are kept.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secrets: Option<Fields>,
}

/// An authorization to start.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewAuthorization {
  pub kind: String,
  /// Where the provider sends the browser back to.
  pub return_to: String,
}

/// An authorization started: where to send the browser.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Authorization {
  pub id: String,
  pub kind: String,
  /// The provider's page.
  pub url: String,
  pub expires_at: i64,
}

/// Unread counts across the accounts.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
  pub accounts: Vec<Account>,
  /// The unread messages of every reachable inbox together.
  pub unread_count: u32,
}

/// A folder of an account's mailbox.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
  pub account_name: String,
  /// The folder's full name on the server: its key.
  pub name: String,
  /// The last step of the name.
  pub short_name: String,
  pub role: Option<FolderRole>,
  pub position: i64,
  pub unread_count: u32,
  pub total_count: u32,
}

/// A folder's change: every message marked read, or every one unread.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FolderPatch {
  pub read: bool,
}

/// A name and an address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Mailbox {
  /// The display name; null where none is given.
  #[serde(default)]
  pub name: Option<String>,
  pub address: String,
}

/// What a part of a message is to the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PartKind {
  /// The plain-text body.
  Text,
  /// The HTML body.
  Html,
  Attachment,
  /// A picture an HTML body shows by its content id.
  Inline,
}

/// A part of a message.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Part {
  /// Its number in the message: `1.2`.
  pub part_id: String,
  pub kind: PartKind,
  pub media_type: String,
  pub charset: Option<String>,
  pub encoding: Option<String>,
  pub file_name: Option<String>,
  /// The encoded size the server reports.
  pub size: u64,
  /// The content id, without angle brackets.
  pub content_id: Option<String>,
}

/// A message.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Message {
  /// Opaque: names the message's folder and its UID there.
  pub id: String,
  pub account_name: String,
  /// Opaque: the same for every message of the conversation.
  pub thread_id: String,
  pub folder_name: String,
  /// Its `Message-ID`, without angle brackets.
  pub internet_message_id: Option<String>,
  pub in_reply_to: Option<String>,
  pub references: Vec<String>,
  pub subject: String,
  pub from: Option<Mailbox>,
  pub to: Vec<Mailbox>,
  pub cc: Vec<Mailbox>,
  pub bcc: Vec<Mailbox>,
  pub reply_to: Vec<Mailbox>,
  /// When it reached its folder, else its date.
  pub at: i64,
  /// Every flag it carries but the labels' keywords.
  pub flags: Vec<String>,
  pub label_ids: Vec<String>,
  /// Where a read receipt is asked to go.
  pub receipt_to: Option<String>,
  pub snippet: String,
  /// The decoded plain-text body; null in a page, and where it has none.
  pub text: Option<String>,
  /// The decoded HTML body; null in a page, and where it has none.
  pub html: Option<String>,
  pub parts: Vec<Part>,
}

/// What a page of messages reads and where it starts.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageQuery {
  /// The folder to read; the inbox where neither it, `q` nor `labelId` is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub folder_name: Option<String>,
  /// The search box's words.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub q: Option<String>,
  /// One label's messages.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label_id: Option<String>,
  /// A message's `at`: the messages older than it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  /// A message's `at`: the messages newer than it, the oldest of them.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// 1 to 100; 50 where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<u32>,
}

/// A message's change: the flags to set and to take off, the labels to put on and to take off, and the folder it
/// should be in. What it does not name stays as it is.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessagePatch {
  /// The flags to set, among those a request may set.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub add_flags: Vec<String>,
  /// The flags to take off, among those a request may set.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub remove_flags: Vec<String>,
  /// The labels to put on, by their ids.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub add_label_ids: Vec<String>,
  /// The labels to take off, by their ids.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub remove_label_ids: Vec<String>,
  /// The folder to move it to.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub folder_name: Option<String>,
}

impl MessagePatch {
  /// Whether the change names nothing at all.
  pub fn names_nothing(&self) -> bool {
    self.add_flags.is_empty()
      && self.remove_flags.is_empty()
      && self.add_label_ids.is_empty()
      && self.remove_label_ids.is_empty()
      && self.folder_name.is_none()
  }
}

/// What a thread is read from beside the inbox and the sent folders.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ThreadQuery {
  /// The folder the thread was opened from.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub folder_name: Option<String>,
}

/// A conversation and its messages.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
  pub id: String,
  pub account_name: String,
  pub subject: String,
  /// Oldest first, each with its bodies.
  pub messages: Vec<Message>,
}

/// A label of an account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Label {
  pub id: String,
  /// 1 to 60 characters, one per name in an account.
  pub name: String,
  /// `#` and six hex digits, in lower case.
  pub colour: String,
  pub position: i64,
}

/// A label to make.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewLabel {
  pub name: String,
  pub colour: String,
}

/// A label's change.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LabelPatch {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub colour: Option<String>,
  /// Its new place among the labels.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub position: Option<i64>,
}

/// An address written to or heard from.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Address {
  pub address: String,
  pub name: Option<String>,
  pub used_count: i64,
  pub last_used_at: i64,
  pub position: i64,
}

/// What the address completion matches.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddressQuery {
  /// Matched against the address and the name.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub q: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// The most items the page holds; 10 where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<u32>,
}

/// An attachment of a draft: a part of the saved draft.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftAttachment {
  pub part_id: String,
  #[serde(default)]
  pub name: String,
  #[serde(default)]
  pub media_type: String,
  #[serde(default)]
  pub size: u64,
}

/// A picture that goes out in a draft's body, whether the body shows it or hides it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftPicture {
  /// What the body names it by, as `cid:<contentId>`; null for one the body spells out itself, in a style or a
  /// comment.
  pub content_id: Option<String>,
  pub name: String,
  pub media_type: String,
  /// Its bytes; for one the body spells out, as near as its text tells.
  pub size: u64,
  /// The bytes, in base64; null unless the read asked for them, and for a picture without a `contentId`.
  #[serde(default)]
  pub content: Option<String>,
}

/// What one draft is read with.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DraftQuery {
  /// Whether each picture comes with its bytes.
  #[serde(default)]
  pub picture_data: bool,
}

/// A message being written, saved in the drafts folder.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
  /// The `Message-ID` it is saved under, without angle brackets.
  pub id: String,
  pub account_name: String,
  pub kind: DraftKind,
  /// Who it is from; null where the saved draft names no sender, and it cannot be sent until it does.
  pub from: Option<Mailbox>,
  pub to: Vec<Mailbox>,
  pub cc: Vec<Mailbox>,
  pub bcc: Vec<Mailbox>,
  pub subject: String,
  /// The HTML it is written in, a picture of its own named by `cid:`.
  pub body: String,
  /// Every picture that goes out in the body, each once.
  #[serde(default)]
  pub pictures: Vec<DraftPicture>,
  /// The names the body shows a picture by, as `cid:<name>`, that no picture of the draft has, each once: each
  /// would go out as a broken picture, so a send is refused unless its `acceptMissingPictures` names it. A quote
  /// may name one its original never held or one past the quote's limit.
  #[serde(default)]
  pub missing_pictures: Vec<String>,
  pub attachments: Vec<DraftAttachment>,
  pub receipt_requested: bool,
  pub in_reply_to: Option<String>,
  pub references: Vec<String>,
  /// The message ID of the message it answers or carries.
  pub original_id: Option<String>,
  pub changed_at: i64,
  /// What a send, a change or an attachment names to be taken only while the draft is as this answer has it;
  /// filled by a draft's own read and by a write that named one, null in every other answer.
  pub revision: Option<String>,
}

/// A draft's start.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewDraft {
  /// The message it answers, by its id.
  #[serde(default)]
  pub reply_to: Option<String>,
  /// Whether it answers every recipient of `replyTo`.
  #[serde(default)]
  pub reply_all: bool,
  /// The message it carries, by its id.
  #[serde(default)]
  pub forward: Option<String>,
}

/// A draft's change: each field given replaces the draft's own.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftPatch {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub to: Option<Vec<Mailbox>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cc: Option<Vec<Mailbox>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bcc: Option<Vec<Mailbox>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub subject: Option<String>,
  /// The whole body, as HTML.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub body: Option<String>,
  /// The new text of a reply or a forward alone, as HTML; plain text goes in `leadText`. The signature and the
  /// quoted original stay as the draft holds them. Never given with `body` or `leadText`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub lead: Option<String>,
  /// The new text of a reply or a forward as plain text, in place of `lead`: nothing in it is read as markup, and
  /// its angle brackets, line breaks and spaces read as they were written.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub lead_text: Option<String>,
  /// The attachments to keep, by `partId`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub attachments: Option<Vec<DraftAttachment>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub receipt_requested: Option<bool>,
  /// The `revision` of the read the change was made on: nothing is changed unless the draft is still that. The
  /// answer then holds the saved draft's own.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub revision: Option<String>,
}

/// A file to attach to a draft.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewAttachment {
  pub name: String,
  pub media_type: String,
  /// The file's bytes, in base64.
  pub content: String,
  /// The `revision` of the read the file is added to: nothing is attached unless the draft is still that. The
  /// answer then holds the saved draft's own.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub revision: Option<String>,
}

/// Where a send stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SendState {
  Waiting,
  Sent,
  Cancelled,
  Failed,
}

impl SendState {
  /// Where a send stands, in the word the answer gives it.
  pub fn name(self) -> &'static str {
    match self {
      Self::Waiting => "waiting",
      Self::Sent => "sent",
      Self::Cancelled => "cancelled",
      Self::Failed => "failed",
    }
  }
}

/// A draft being sent.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Send {
  pub id: String,
  pub account_name: String,
  pub draft_id: String,
  pub state: SendState,
  pub send_at: i64,
  /// Why it failed, in English; null unless it did.
  pub failure: Option<String>,
  /// The code of the refusal it failed on, `upstream-failed` where the mail server failed; null unless it failed.
  pub failure_code: Option<String>,
}

/// A send to make.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewSend {
  pub draft_id: String,
  /// When it goes; after the account's undo span where null.
  #[serde(default)]
  pub send_at: Option<i64>,
  /// The `revision` of the read the send was agreed on: the draft goes only while it is still that; sent as
  /// it stands where left out.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub revision: Option<String>,
  /// The `missingPictures` the person was told of and said to send without, by name. A missing picture not named
  /// here refuses the send.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub accept_missing_pictures: Vec<String>,
}

/// A read receipt to send.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewReceipt {
  pub message_id: String,
}

/// A read receipt sent.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
  pub message_id: String,
  pub sent: bool,
}

/// Whether a rule needs all of its conditions or any one, and the conditions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RuleMatching {
  pub kind: RuleMatch,
  pub conditions: Vec<RuleCondition>,
}

/// A filter rule.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Rule {
  pub id: i64,
  pub position: i64,
  #[serde(rename = "match")]
  pub matching: RuleMatching,
  pub actions: Vec<RuleAction>,
  pub on: bool,
}

/// A rule to make.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRule {
  #[serde(rename = "match")]
  pub matching: RuleMatching,
  pub actions: Vec<RuleAction>,
  #[serde(default = "on")]
  pub on: bool,
}

fn on() -> bool {
  true
}

/// A rule's change.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RulePatch {
  /// Its new place among the rules.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub position: Option<i64>,
  #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
  pub matching: Option<RuleMatching>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub actions: Option<Vec<RuleAction>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub on: Option<bool>,
}

/// A run of the rules over a folder to make.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewRuleRun {
  pub folder_name: String,
}

/// What a run of the rules did.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RuleRun {
  pub folder_name: String,
  pub moved_count: u32,
  pub labelled_count: u32,
}

/// A sender always sent to spam.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SpamSender {
  pub address: String,
}

/// An account's settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
  /// Markup, at most 200,000 characters.
  pub signature: String,
  /// How long a send waits before it goes: 0 to 30,000.
  pub undo_send_ms: i64,
  /// Whether a new draft asks for a read receipt.
  pub read_receipts: bool,
  /// Whether a message's outside pictures are shown as it opens.
  pub show_images: bool,
  /// Every always-spam sender; changed through its own route alone.
  pub spam_senders: Vec<String>,
}

/// A change of an account's settings.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsPatch {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub signature: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub undo_send_ms: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub read_receipts: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub show_images: Option<bool>,
}

/// What an owner's removal counts and takes (`docs/api.md`, 「Removing an owner」).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub struct OwnerHeld {
  /// The owner's mail accounts.
  pub accounts: i64,
  /// The owner's own servers.
  pub servers: i64,
}

/// What a unit's removal counts and takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub struct UnitHeld {
  /// The servers the unit's link holds that no account stands on.
  pub servers: i64,
  /// The servers the unit's link holds that an account still stands on, which stay.
  pub servers_in_use: i64,
}

/// What a removal would take now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemovalCounts<T> {
  pub counts: T,
}

/// What a removal took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Removed<T> {
  pub removed: T,
}

/// The company a unit's removal may name, which the service does not read.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct UnitRemovalQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub company: Option<String>,
}
