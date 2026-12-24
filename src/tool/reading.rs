//! The reading entries of the hosted tool (`docs/api.md`, 「The hosted tool」): the accounts, folders and labels
//! the person holds, the messages of a folder, a label or a search, one message, one conversation, one draft,
//! and the mail that person sent on one day, read on their own machine. Each entry is one call of the service's
//! route, under the same names and with the same fields, answered for the person whose own words the turn the
//! call answers holds: no entry is given an owner to read for, and a page carries no body.

use chrono::DateTime;
use chrono_tz::Tz;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::showing::{drafted, heading, paged, shortened, whole, written};
use super::{Answer, Calling, Entry, Schemas, refused, schemas_of};
use crate::sent_mail::{Recipient, RecipientKind, SentMail, SentMailAsk, SentMessage, read};
use crate::wire::{
  Account, Draft, Folder, Label, ListQuery, Message, MessageQuery, Page, Thread, ThreadQuery,
};
use crate::writing::compose::html_to_text;

/// `mail_accounts`: the paging of the person's own account list.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_accounts input")]
struct AccountsAsk {
  /// The position of the last account read: the accounts after it.
  #[serde(default)]
  after: Option<i64>,
  /// The most accounts the answer holds; the whole list where none is given.
  #[serde(default)]
  limit: Option<u32>,
}

/// `mail_folders`: one account's folders, paged by position.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_folders input")]
struct FoldersAsk {
  /// The account to read, as `mail_accounts` names it.
  account_name: String,
  /// The position of the last folder read: the folders after it.
  #[serde(default)]
  after: Option<i64>,
  /// The most folders the answer holds; the whole list where none is given.
  #[serde(default)]
  limit: Option<u32>,
}

/// `mail_labels`: one account's labels, paged by position.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_labels input")]
struct LabelsAsk {
  /// The account to read, as `mail_accounts` names it.
  account_name: String,
  /// The position of the last label read: the labels after it.
  #[serde(default)]
  after: Option<i64>,
  /// The most labels the answer holds; the whole list where none is given.
  #[serde(default)]
  limit: Option<u32>,
}

/// `mail_messages`: what a page of messages reads, and where it starts.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_messages input")]
struct MessagesAsk {
  /// The account to read, as `mail_accounts` names it.
  account_name: String,
  /// The folder to read; the inbox where neither it, `q` nor `labelId` is given.
  #[serde(default)]
  folder_name: Option<String>,
  /// The search box's words: `from:`, `to:`, `subject:`, `label:`, `in:` (a folder, or `spam`, `trash`,
  /// `sent`, `drafts`, `starred`), `is:unread`, `is:starred`, `has:attachment`, `before:` and `after:` with a
  /// date such as `2026-10-01`, and plain words of the text.
  #[serde(default)]
  q: Option<String>,
  /// One label's messages, by the id `mail_labels` gives.
  #[serde(default)]
  label_id: Option<String>,
  /// A message's `at`: the messages older than it.
  #[serde(default)]
  before: Option<i64>,
  /// A message's `at`: the messages newer than it, the oldest of them.
  #[serde(default)]
  after: Option<i64>,
  /// 1 to 100; 50 where none is given.
  #[serde(default)]
  limit: Option<u32>,
}

/// `mail_message`: one message, with its bodies.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_message input")]
struct MessageAsk {
  /// The account to read, as `mail_accounts` names it.
  account_name: String,
  /// The message's id, as `mail_messages` gives it. An id names a message in one folder only: a move gives a
  /// new one.
  message_id: String,
  /// Whether the answer keeps the message's HTML body beside its text. Left out or false, a message holding a
  /// text is answered with `html` null, and one holding HTML alone keeps it; ask where the formatting of the
  /// message matters.
  #[serde(default)]
  html: bool,
}

/// `mail_thread`: one conversation, with every message's bodies.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_thread input")]
struct ThreadAsk {
  /// The account to read, as `mail_accounts` names it.
  account_name: String,
  /// The conversation's id, as `mail_messages` gives it.
  thread_id: String,
  /// The folder the conversation was opened from, read beside the inbox and the sent folders.
  #[serde(default)]
  folder_name: Option<String>,
  /// Whether every message of the answer keeps its HTML body beside its text. Left out or false, a message
  /// holding a text is answered with `html` null, and one holding HTML alone keeps it; ask where the formatting
  /// of a message matters.
  #[serde(default)]
  html: bool,
}

/// `mail_draft_read`: one draft, read as it is to be shown before it is sent.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_draft_read input")]
struct DraftReadAsk {
  /// The account the draft stands in, as `mail_accounts` names it.
  account_name: String,
  /// The draft's id, as `mail_draft` gives it.
  draft_id: String,
  /// Whether the answer keeps the HTML the draft is written in. Left out or false, `body` is `""`, since the
  /// HTML would fill the conversation; `text` says its words and `pictures` lists its pictures either way.
  #[serde(default)]
  html: bool,
}

/// A draft as `mail_draft_read` answers it: the draft's own fields, and its body as plain text.
#[derive(Serialize, JsonSchema)]
struct DraftReading {
  #[serde(flatten)]
  draft: Draft,
  /// The body's words as the sent message's plain text writes them.
  text: String,
}

/// `mail_accounts`: `GET /accounts`, the person's own accounts.
struct ReadAccounts;

impl Entry for ReadAccounts {
  const NAME: &'static str = "mail_accounts";

  fn schemas(&self) -> Schemas {
    schemas_of::<AccountsAsk, Page<Account>>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: AccountsAsk = call.ask()?;
    let query = ListQuery {
      after: ask.after,
      limit: ask.limit,
    };
    let page = call.mail().accounts(&query).await.map_err(refused)?;
    let lines = page
      .items
      .iter()
      .map(|account| {
        let reached =
          if account.reachable { String::new() } else { ", the server did not answer".to_owned() };

        format!("{} {}: {} unread{}", account.name, account.address, account.unread_count, reached)
      })
      .collect();

    Ok(Answer::reading(
      paged(lines, &page, |account| format!("after set to {}", account.position)),
      written(&page)?,
    ))
  }
}

/// `mail_folders`: `GET /accounts/{accountName}/folders`.
struct ReadFolders;

impl Entry for ReadFolders {
  const NAME: &'static str = "mail_folders";

  fn schemas(&self) -> Schemas {
    schemas_of::<FoldersAsk, Page<Folder>>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: FoldersAsk = call.ask()?;
    let query = ListQuery {
      after: ask.after,
      limit: ask.limit,
    };
    let page = call.mail().folders(&ask.account_name, &query).await.map_err(refused)?;
    let lines = page
      .items
      .iter()
      .map(|folder| {
        let role = folder.role.map(|role| format!(" [{}]", role.name())).unwrap_or_default();

        format!("{}{}: {} unread of {}", folder.name, role, folder.unread_count, folder.total_count)
      })
      .collect();

    Ok(Answer::reading(
      paged(lines, &page, |folder| format!("after set to {}", folder.position)),
      written(&page)?,
    ))
  }
}

/// `mail_labels`: `GET /accounts/{accountName}/labels`.
struct ReadLabels;

impl Entry for ReadLabels {
  const NAME: &'static str = "mail_labels";

  fn schemas(&self) -> Schemas {
    schemas_of::<LabelsAsk, Page<Label>>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: LabelsAsk = call.ask()?;
    let query = ListQuery {
      after: ask.after,
      limit: ask.limit,
    };
    let page = call.mail().labels(&ask.account_name, &query).await.map_err(refused)?;
    let lines = page
      .items
      .iter()
      .map(|label| format!("{} {} {}", label.id, label.name, label.colour))
      .collect();

    Ok(Answer::reading(
      paged(lines, &page, |label| format!("after set to {}", label.position)),
      written(&page)?,
    ))
  }
}

/// `mail_messages`: `GET /accounts/{accountName}/messages`, a page of messages, bodies left out.
struct ReadMessages;

impl Entry for ReadMessages {
  const NAME: &'static str = "mail_messages";

  fn schemas(&self) -> Schemas {
    schemas_of::<MessagesAsk, Page<Message>>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: MessagesAsk = call.ask()?;
    let query = MessageQuery {
      folder_name: ask.folder_name,
      q: ask.q,
      label_id: ask.label_id,
      before: ask.before,
      after: ask.after,
      limit: ask.limit,
    };
    let zone = call.zone()?;
    let page = call.mail().messages(&ask.account_name, &query).await.map_err(refused)?;
    let lines = page.items.iter().map(|message| heading(message, zone)).collect();

    Ok(Answer::reading(
      paged(lines, &page, |message| format!("before set to {}", message.at)),
      written(&page)?,
    ))
  }
}

/// `mail_message`: `GET /accounts/{accountName}/messages/{messageId}`, one message with its bodies.
struct ReadMessage;

impl Entry for ReadMessage {
  const NAME: &'static str = "mail_message";

  fn schemas(&self) -> Schemas {
    schemas_of::<MessageAsk, Message>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: MessageAsk = call.ask()?;
    let zone = call.zone()?;
    let mut message = call.mail().message(&ask.account_name, &ask.message_id).await.map_err(refused)?;
    keep_html(&mut message, ask.html);

    Ok(Answer::reading(whole(&message, zone), written(&message)?))
  }
}

/// `mail_thread`: `GET /accounts/{accountName}/threads/{threadId}`, one conversation, oldest first.
struct ReadThread;

impl Entry for ReadThread {
  const NAME: &'static str = "mail_thread";

  fn schemas(&self) -> Schemas {
    schemas_of::<ThreadAsk, Thread>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: ThreadAsk = call.ask()?;
    let query = ThreadQuery {
      folder_name: ask.folder_name,
    };
    let zone = call.zone()?;
    let mut thread =
      call.mail().thread(&ask.account_name, &ask.thread_id, &query).await.map_err(refused)?;
    thread.messages.iter_mut().for_each(|message| keep_html(message, ask.html));
    let head = format!("{} messages of \"{}\", oldest first.", thread.messages.len(), thread.subject);
    let lines = std::iter::once(head).chain(
      thread
        .messages
        .iter()
        .flat_map(|message| whole(message, zone).into_iter().chain(std::iter::once(String::new()))),
    );

    Ok(Answer::reading(lines.collect::<Vec<_>>(), written(&thread)?))
  }
}

/// `mail_draft_read`: `GET /accounts/{accountName}/drafts/{draftId}`, one draft with its body and the revision
/// `mail_send` names.
struct ReadDraft;

impl Entry for ReadDraft {
  const NAME: &'static str = "mail_draft_read";

  fn schemas(&self) -> Schemas {
    schemas_of::<DraftReadAsk, DraftReading>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: DraftReadAsk = call.ask()?;
    let mut draft = call.mail().draft(&ask.account_name, &ask.draft_id).await.map_err(refused)?;
    let text = html_to_text(&draft.body);
    let mut lines = drafted(&draft);

    if let Some(revision) = &draft.revision {
      lines.push(format!("revision: {revision}"));
    }
    lines.push(String::new());
    lines.push(if text.is_empty() { "no body".to_owned() } else { shortened(&text) });

    if !ask.html {
      draft.body.clear();
    }

    Ok(Answer::reading(lines, written(&DraftReading { draft, text })?))
  }
}

/// `mail_sent`: the mail the person sent on one day, read on their own machine (`docs/mail.md`, 「A person's
/// sent mail, read on their own machine」).
struct ReadSentDay;

impl Entry for ReadSentDay {
  const NAME: &'static str = "mail_sent";

  fn schemas(&self) -> Schemas {
    schemas_of::<SentMailAsk, SentMail>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: SentMailAsk = call.ask()?;
    let zone = call.zone()?;
    let sent = read(call.settings(), call.account(), &ask, call.now()).await?;
    let head = format!(
      "{} messages sent on {}, read from {} on {}.",
      sent.messages.len(),
      sent.day,
      sent.road,
      sent.node
    );
    let lines = std::iter::once(head).chain(sent.messages.iter().map(|message| sent_line(message, zone)));

    Ok(Answer::reading(lines.collect::<Vec<_>>(), written(&sent)?))
  }
}

crate::tool_entry!(ReadAccounts);
crate::tool_entry!(ReadFolders);
crate::tool_entry!(ReadLabels);
crate::tool_entry!(ReadMessages);
crate::tool_entry!(ReadMessage);
crate::tool_entry!(ReadThread);
crate::tool_entry!(ReadDraft);
crate::tool_entry!(ReadSentDay);

/// A message's HTML body stands in the answer where the call asked for it, or where HTML is the only body the
/// message holds. The service's route is answered unchanged: the entry leaves the HTML out of what it answers.
fn keep_html(message: &mut Message, asked: bool) {
  if !asked && message.text.is_some() {
    message.html = None;
  }
}

/// One message sent as a line: its time, its subject and its recipients by kind.
fn sent_line(message: &SentMessage, zone: Tz) -> String {
  let at = DateTime::from_timestamp_millis(message.sent_at)
    .map(|sent| sent.with_timezone(&zone).format("%H:%M").to_string())
    .unwrap_or_default();
  let to = [RecipientKind::To, RecipientKind::Cc, RecipientKind::Bcc]
    .into_iter()
    .filter_map(|kind| {
      let named: Vec<String> =
        message.recipients.iter().filter(|one| one.kind == kind).map(sent_recipient).collect();

      (!named.is_empty()).then(|| format!("{kind}: {}", named.join(", ")))
    })
    .collect::<Vec<_>>()
    .join("; ");

  format!("{at} {} ({to})", message.subject)
}

/// A recipient of a sent message: the name and the address in angle brackets, either alone where the other is
/// missing.
fn sent_recipient(recipient: &Recipient) -> String {
  match (recipient.name.trim(), recipient.address.as_deref()) {
    ("", Some(address)) => address.to_owned(),
    (name, Some(address)) if name != address => format!("{name} <{address}>"),
    (name, _) => name.to_owned(),
  }
}
