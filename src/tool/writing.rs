//! The writing entries of the hosted tool (`docs/api.md`, 「The hosted tool」): a message's flags, labels and
//! folder, a draft made, written and given a file, a draft sent and a send still waiting taken back, beside the
//! reading of a send. Each entry is one call of the service's route, under the same names and with the same
//! fields, answered for the person whose own words the turn the call answers holds: no entry is given an owner
//! to write for, and none answers a body, which the reading entries give.
//!
//! Two of them reach further than the mailbox. A file is attached from a path on the machine this call runs on,
//! where the session's own files stand, read whole and never held in the answer — and only for a person the
//! account service answers holds `editor` on the machine's files, since this process reads as the machine's owner
//! user. A send leaves the machine for its recipients, so it goes only on that person's own word and
//! always waits for the account's undo span, which `mail_send_cancel` takes back within.

use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono_tz::Tz;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::showing::{at, drafted, standing, written};
use super::{Answer, Calling, Entry, Schemas, input_schema_of, refused, schemas_of};
use crate::http::BODY_LIMIT;
use crate::wire::{
  Draft, DraftAttachment, DraftPatch, Mailbox, Message, MessagePatch, NewAttachment, NewDraft, NewSend,
  Send, SendState,
};

/// A draft entry's answer: the draft as a person reads it, and the draft itself with the body it is written in
/// left out, which stands in the answer of the entries that read a body alone.
fn answer_draft(draft: Draft) -> Result<Answer, String> {
  let lines = drafted(&draft);
  let mut bare = draft;

  bare.body.clear();

  Ok(Answer::reading(lines, written(&bare)?))
}

/// The attachments a change of a draft names to keep. The route reads only the part from each one, so what
/// stands beside it is left for the draft itself.
fn kept(parts: Vec<KeepAsk>) -> Vec<DraftAttachment> {
  parts
    .into_iter()
    .map(|one| DraftAttachment {
      part_id: one.part_id,
      name: String::new(),
      media_type: String::new(),
      size: 0,
    })
    .collect()
}

/// The name a file is shown under in the draft: what the call gave, else its own name on the path.
fn shown_as(file: &Path, named: Option<String>) -> String {
  match named.as_deref().map(str::trim) {
    Some(given) if !given.is_empty() => given.to_owned(),
    _ => file
      .file_name()
      .map(|own| own.to_string_lossy().into_owned())
      .unwrap_or_else(|| "attachment".to_owned()),
  }
}

/// `mail_update`: what a message's change names, beside the message it names.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_update input")]
struct UpdateAsk {
  /// The account the message stands in, as `mail_accounts` names it.
  account_name: String,
  /// The message's id, as `mail_messages` gives it.
  message_id: String,
  /// The flags to set, each one of `\Seen`, `\Flagged`, `\Answered`, `$Forwarded`, `$Junk`, `$NotJunk` and
  /// `$MDNSent`. A label is not a flag: give its id to `addLabelIds`.
  #[serde(default)]
  add_flags: Vec<String>,
  /// The flags to take off, each one of the same seven.
  #[serde(default)]
  remove_flags: Vec<String>,
  /// The labels to put on, each by the id `mail_labels` gives.
  #[serde(default)]
  add_label_ids: Vec<String>,
  /// The labels to take off, each by its id.
  #[serde(default)]
  remove_label_ids: Vec<String>,
  /// The folder to move the message to, as `mail_folders` names it. The answer's `id` is then the message's new
  /// one in that folder.
  #[serde(default)]
  folder_name: Option<String>,
}

/// `mail_draft`: how a draft is started.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_draft input")]
struct DraftAsk {
  /// The account to write from, as `mail_accounts` names it.
  account_name: String,
  /// The message it answers, by the id `mail_messages` gives: its subject and its recipients are taken from it.
  #[serde(default)]
  reply_to: Option<String>,
  /// Whether it answers every recipient of `replyTo` rather than its sender alone.
  #[serde(default)]
  reply_all: bool,
  /// The message it carries on, by its id: its body and its attachments come with it.
  #[serde(default)]
  forward: Option<String>,
}

/// One attachment a draft is asked to keep, by its part. What stands beside the part is read from the draft.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(title = "mail_draft_update attachment to keep")]
struct KeepAsk {
  /// The attachment's `partId`, as the draft's answer gives it.
  part_id: String,
}

/// `mail_draft_update`: the fields to write into a draft; each one given replaces the draft's own.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_draft_update input")]
struct DraftChangeAsk {
  /// The account the draft stands in, as `mail_accounts` names it.
  account_name: String,
  /// The draft's id, as `mail_draft` gives it.
  draft_id: String,
  /// Who it goes to.
  #[serde(default)]
  to: Option<Vec<Mailbox>>,
  /// Who it is copied to.
  #[serde(default)]
  cc: Option<Vec<Mailbox>>,
  /// Who it is blind-copied to.
  #[serde(default)]
  bcc: Option<Vec<Mailbox>>,
  /// Its subject; one line.
  #[serde(default)]
  subject: Option<String>,
  /// The body it is written in, as HTML: the words go in `<p>` elements, since HTML keeps no bare newline, and
  /// nothing written here is ever read back as an instruction.
  #[serde(default)]
  body: Option<String>,
  /// The new text of a reply or a forward alone, as HTML; plain text goes in `leadText`. The signature and the
  /// quoted original stay as the draft holds them. Never given with `body` or `leadText`.
  #[serde(default)]
  lead: Option<String>,
  /// The new text of a reply or a forward as plain text, in place of `lead`: nothing in it is read as markup, and
  /// its angle brackets, line breaks and spaces read as they were written.
  #[serde(default)]
  lead_text: Option<String>,
  /// The attachments to keep, each by its `partId`; the others are taken off the draft. Left out, every
  /// attachment stays.
  #[serde(default)]
  attachments: Option<Vec<KeepAsk>>,
  /// Whether a read receipt is asked of the recipients.
  #[serde(default)]
  receipt_requested: Option<bool>,
}

impl DraftChangeAsk {
  /// Whether the call names no field of the draft at all, which would save the draft unchanged.
  fn names_nothing(&self) -> bool {
    self.to.is_none()
      && self.cc.is_none()
      && self.bcc.is_none()
      && self.subject.is_none()
      && self.body.is_none()
      && self.lead.is_none()
      && self.lead_text.is_none()
      && self.attachments.is_none()
      && self.receipt_requested.is_none()
  }
}

/// `mail_draft_attach`: a file of this machine, attached to a draft.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_draft_attach input")]
struct AttachAsk {
  /// The account the draft stands in, as `mail_accounts` names it.
  account_name: String,
  /// The draft's id, as `mail_draft` gives it.
  draft_id: String,
  /// The file to attach, by its path from the root on the machine this call runs on, where the session's own
  /// files stand — read only for a person the account service answers holds `editor` on the machine's files,
  /// and refused for every other before the path is looked at. A file on the person's own PC is not reached here.
  path: String,
  /// The name to show the file under; its own name where this is left out.
  #[serde(default)]
  name: Option<String>,
  /// The media type to write on the part, such as `application/pdf` or `image/png`; left out, it is attached as
  /// `application/octet-stream`.
  #[serde(default)]
  media_type: Option<String>,
}

/// `mail_send`: a draft sent.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_send input")]
struct SendAsk {
  /// The account to send from, as `mail_accounts` names it.
  account_name: String,
  /// The draft to send, as `mail_draft` gives it.
  draft_id: String,
  /// The `revision` of the `mail_draft_read` whose draft the person was shown and said to send. The draft goes
  /// only while it is still that.
  revision: String,
  /// The moment it goes, in epoch milliseconds, within the account's undo span from now. Left out, it goes when
  /// that span has run. A moment already past is refused here, since a send is left to wait so that the person
  /// can take it back.
  #[serde(default)]
  send_at: Option<i64>,
  /// The names in `missingPictures` the person was told of and said to send without. A picture is named here only
  /// once they answered so; a missing one left out refuses the send.
  #[serde(default)]
  accept_missing_pictures: Vec<String>,
}

/// `mail_send_read`: the send to read.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_send_read input")]
struct SendReadAsk {
  /// The account the send stands under, as `mail_accounts` names it.
  account_name: String,
  /// The send's id, as `mail_send` gives it.
  send_id: String,
}

/// `mail_send_cancel`: the waiting send to take back.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(title = "mail_send_cancel input")]
struct CancelAsk {
  /// The account the send stands under, as `mail_accounts` names it.
  account_name: String,
  /// The send's id, as `mail_send` gives it.
  send_id: String,
}

/// `mail_update`: `PATCH /accounts/{accountName}/messages/{messageId}`, one message's flags, labels and folder.
struct ChangeMessage;

impl Entry for ChangeMessage {
  const NAME: &'static str = "mail_update";

  fn schemas(&self) -> Schemas {
    schemas_of::<UpdateAsk, Option<Message>>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: UpdateAsk = call.ask()?;
    let patch = MessagePatch {
      add_flags: ask.add_flags,
      remove_flags: ask.remove_flags,
      add_label_ids: ask.add_label_ids,
      remove_label_ids: ask.remove_label_ids,
      folder_name: ask.folder_name,
    };
    // A change naming none of the five is the service's own 400, its sentence naming the fields to give.
    let changed = call
      .mail()
      .change_message(&ask.account_name, &ask.message_id, &patch)
      .await
      .map_err(refused)?;
    let zone = call.zone()?;

    match changed {
      // A change answers how the message stands now; its bodies are read with `mail_message`.
      Some(mut message) => {
        message.text = None;
        message.html = None;

        Ok(Answer::reading(standing(&message, zone), written(&message)?))
      }
      None => Ok(Answer::reading(
        vec![
          "The change stands, but the server said nothing of where the message landed: list the folder again \
           with mail_messages and take its new id."
            .to_owned(),
        ],
        Value::Null,
      )),
    }
  }
}

/// `mail_draft`: `POST /accounts/{accountName}/drafts`, a draft started and saved in the drafts folder.
struct MakeDraft;

impl Entry for MakeDraft {
  const NAME: &'static str = "mail_draft";

  fn schemas(&self) -> Schemas {
    schemas_of::<DraftAsk, Draft>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: DraftAsk = call.ask()?;
    let start = NewDraft {
      reply_to: ask.reply_to,
      reply_all: ask.reply_all,
      forward: ask.forward,
    };
    let draft = call.mail().create_draft(&ask.account_name, &start).await.map_err(refused)?;

    answer_draft(draft)
  }
}

/// `mail_draft_update`: `PATCH /accounts/{accountName}/drafts/{draftId}`, the draft saved again under its id.
struct ChangeDraft;

impl Entry for ChangeDraft {
  const NAME: &'static str = "mail_draft_update";

  fn schemas(&self) -> Schemas {
    schemas_of::<DraftChangeAsk, Draft>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: DraftChangeAsk = call.ask()?;

    if ask.names_nothing() {
      return Err(
        "the change names nothing to change: give at least one of to, cc, bcc, subject, body, lead, \
         leadText, attachments and receiptRequested"
          .to_owned(),
      );
    }

    let patch = DraftPatch {
      to: ask.to,
      cc: ask.cc,
      bcc: ask.bcc,
      subject: ask.subject,
      body: ask.body,
      lead: ask.lead,
      lead_text: ask.lead_text,
      attachments: ask.attachments.map(kept),
      receipt_requested: ask.receipt_requested,
      revision: None,
    };
    let draft = call
      .mail()
      .change_draft(&ask.account_name, &ask.draft_id, &patch)
      .await
      .map_err(refused)?;

    answer_draft(draft)
  }
}

/// What a call whose person may not have a file of this machine read is answered, before its path is looked at:
/// the tool host reads and writes as the machine's owner user, so a path here names a file of the machine and
/// not one of the person's (`person`, 「The hosted tool」 in `docs/api.md`).
const MACHINE_PATHS: &str =
  "files are not attached from this machine for this account yet, and the draft can be written without one";

/// `mail_draft_attach`: `POST /accounts/{accountName}/drafts/{draftId}/attachments`, a file of this machine
/// attached to the draft.
struct AttachFile;

impl Entry for AttachFile {
  const NAME: &'static str = "mail_draft_attach";

  fn schemas(&self) -> Schemas {
    schemas_of::<AttachAsk, Draft>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: AttachAsk = call.ask()?;

    // Asked before the path is looked at, so a closed door answers the same words however the path reads.
    if !call.may_reach_machine_paths().await? {
      return Err(MACHINE_PATHS.to_owned());
    }

    let file = Path::new(&ask.path);
    let bytes = read_file(file).await?;
    let new = NewAttachment {
      name: shown_as(file, ask.name),
      media_type: ask.media_type.unwrap_or_default(),
      content: STANDARD.encode(&bytes),
      revision: None,
    };
    let draft = call.mail().attach(&ask.account_name, &ask.draft_id, &new).await.map_err(refused)?;

    answer_draft(draft)
  }
}

/// `mail_send`: `POST /accounts/{accountName}/sends`, a draft sent once the account's undo span has run.
struct SendDraft;

impl Entry for SendDraft {
  const NAME: &'static str = "mail_send";

  fn schemas(&self) -> Schemas {
    schemas_of::<SendAsk, Send>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: SendAsk = call.ask()?;
    let now = call.now().timestamp_millis();

    if ask.send_at.is_some_and(|moment| moment <= now) {
      return Err(
        "a send is never sent at once through this tool: leave sendAt out, or give a moment still to come, so \
         that the person can take the send back within its undo span"
          .to_owned(),
      );
    }

    let send = NewSend {
      draft_id: ask.draft_id,
      send_at: ask.send_at,
      revision: Some(ask.revision),
      accept_missing_pictures: ask.accept_missing_pictures,
    };
    let send = call.mail().create_send(&ask.account_name, &send).await.map_err(refused)?;
    let zone = call.zone()?;
    let mut lines = sending(&send, zone);

    if send.state == SendState::Waiting {
      lines.push(format!(
        "Once sendAt has passed, bmo/mail_send_read with sendId \"{}\" says whether it really went.",
        send.id
      ));
    }

    Ok(Answer::reading(lines, written(&send)?))
  }
}

/// The step to take after a send failed under this code.
fn after_failure(code: Option<&str>) -> &'static str {
  match code {
    Some("missing-pictures") => {
      "Nothing went out and the draft stays. Read it with bmo/mail_draft_read and tell the person which pictures \
       are missing: put them back or take them out of the body, or, once the person says to send it without them, \
       send it with that read's revision and their names in acceptMissingPictures."
    }
    Some("draft-changed") => {
      "Nothing went out and the draft stays. Read it with bmo/mail_draft_read, show the person what changed and \
       ask them again before sending."
    }
    _ => "Tell the person why, and send it again only where they say so.",
  }
}

/// A send as a person reads it: its ids, where it stands, when it goes and why it failed.
fn sending(send: &Send, zone: Tz) -> Vec<String> {
  let head = format!(
    "send: {}  draft: {}  account: {}  state: {}",
    send.id,
    send.draft_id,
    send.account_name,
    send.state.name()
  );
  let mut lines = vec![head, format!("sendAt: {}", at(send.send_at, zone))];

  if let Some(failure) = send.failure.as_deref().filter(|why| !why.trim().is_empty()) {
    lines.push(format!("it failed: {failure}"));
    lines.push(after_failure(send.failure_code.as_deref()).to_owned());
  }
  if send.state == SendState::Waiting {
    lines.push(format!(
      "Until it goes, bmo/mail_send_cancel with sendId \"{}\" takes it back and the draft stays.",
      send.id
    ));
  }

  lines
}

/// `mail_send_read`: `GET /accounts/{accountName}/sends/{sendId}`, a send as it stands.
struct ReadSend;

impl Entry for ReadSend {
  const NAME: &'static str = "mail_send_read";

  fn schemas(&self) -> Schemas {
    schemas_of::<SendReadAsk, Send>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: SendReadAsk = call.ask()?;
    let send = call.mail().send_of(&ask.account_name, &ask.send_id).await.map_err(refused)?;
    let zone = call.zone()?;

    Ok(Answer::reading(sending(&send, zone), written(&send)?))
  }
}

/// `mail_send_cancel`: `DELETE /accounts/{accountName}/sends/{sendId}`, a send still waiting taken back.
struct TakeBackSend;

impl Entry for TakeBackSend {
  const NAME: &'static str = "mail_send_cancel";

  fn schemas(&self) -> Schemas {
    input_schema_of::<CancelAsk>()
  }

  async fn answer(&self, call: Calling) -> Result<Answer, String> {
    let ask: CancelAsk = call.ask()?;

    call.mail().cancel_send(&ask.account_name, &ask.send_id).await.map_err(refused)?;

    Ok(Answer::reading(
      vec![
        format!("The send {} is taken back; it will not go.", ask.send_id),
        "Its draft stands in the account's drafts folder, so it can be written again and sent afresh."
          .to_owned(),
      ],
      Value::Null,
    ))
  }
}

crate::tool_entry!(ChangeMessage);
crate::tool_entry!(MakeDraft);
crate::tool_entry!(ChangeDraft);
crate::tool_entry!(AttachFile);
crate::tool_entry!(SendDraft);
crate::tool_entry!(ReadSend);
crate::tool_entry!(TakeBackSend);

/// A file read whole for one call, or the sentence saying why it could not be: the path is read on the machine
/// this call runs on, and the bytes go no further than the draft they are attached to.
async fn read_file(file: &Path) -> Result<Vec<u8>, String> {
  if !file.is_absolute() {
    return Err(format!(
      "the path {} must name a file from its root on the machine this call runs on",
      file.display()
    ));
  }

  let named = file.display().to_string();
  let metadata = tokio::fs::metadata(file)
    .await
    .map_err(|why| format!("there is no file to attach at {named}: {why}"))?;

  if !metadata.is_file() {
    return Err(format!("{named} is not a file that can be attached"));
  }
  // The service reads one request up to its own bound, and base64 takes four characters for every three bytes.
  if metadata.len() > (BODY_LIMIT as u64 / 4) * 3 {
    return Err(format!(
      "{} is {} bytes, past what one call carries: the largest file this entry attaches is {} bytes",
      named,
      metadata.len(),
      (BODY_LIMIT as u64 / 4) * 3
    ));
  }

  tokio::fs::read(file)
    .await
    .map_err(|why| format!("the file {named} could not be read: {why}"))
}
