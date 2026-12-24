//! Drafts (`docs/mail.md`, 「Writing」): a draft is a message in the drafts folder, named by the `Message-ID`
//! it keeps across every save. A save writes the new copy first and deletes the one it replaces afterwards,
//! so a save that fails midway never loses the older copy.

use std::path::Path;

use mail_parser::{Address, HeaderName, MessageParser, MimeHeaders};

use crate::adapters::Pending;
use crate::fault::MailFault;
use crate::http::Refused;
use crate::imap::conversation::id_key;
use crate::imap::folders::{ensure_role_folder, folders_of, role_folders};
use crate::imap::messages::{addresses, open_part, read_message};
use crate::imap::search::Search;
use crate::imap::session::MailSession;
use crate::imap::{append_landing, expunge, flag_name, store_flags, uid_fetch, uid_search};
use crate::mail::{
  AttachmentRef, Draft, DraftKind, FolderRole, MailAddress, MailMessage, MailRef, OpenedPart, Picture,
};
use crate::members::{bare_id, mailbox};
use crate::wire;
use crate::writing::compose::{
  DRAFT_KIND_HEADER, DRAFT_ORIGINAL_HEADER, Purpose, ResolvedAttachment, build_message, escape_html,
  new_message_id, sender_of,
};
use crate::writing::pictures::{carry, file_name, picture_named, shown_names, spelled_out};
use crate::writing::staging::read_staged;

/// What a draft's attachments that are parts of a message are read from: the mailbox the message stands in.
pub trait PartSource: Sync {
  /// A part of a message, whole, its transfer encoding undone; none where the message or the part is gone.
  fn open_part<'a>(&'a self, at: &'a MailRef, part: &'a str) -> Pending<'a, Option<OpenedPart>>;
}

impl PartSource for MailSession {
  fn open_part<'a>(&'a self, at: &'a MailRef, part: &'a str) -> Pending<'a, Option<OpenedPart>> {
    Box::pin(open_part(self, at, part))
  }
}

/// Every attachment's bytes: a staged file from the staging folder, a part from the mailbox.
pub async fn resolve_attachments(
  source: &dyn PartSource,
  staging: &Path,
  refs: &[AttachmentRef],
) -> Result<Vec<ResolvedAttachment>, MailFault> {
  let mut resolved = Vec::new();

  for at in refs {
    match at {
      AttachmentRef::Upload { id, filename, .. } => {
        let Some(staged) = read_staged(staging, id) else {
          return Err(MailFault::server(format!("the staged file {filename} is no longer there")));
        };

        resolved.push(ResolvedAttachment {
          filename: staged.filename,
          kind: staged.kind,
          content: staged.content,
        });
      }
      AttachmentRef::Part {
        folder,
        uid,
        part,
        filename,
        kind,
        ..
      } => {
        let at = MailRef {
          folder: folder.clone(),
          uid: *uid,
        };
        let Some(opened) = source.open_part(&at, part).await? else {
          return Err(MailFault::server(format!("the attachment {filename} is no longer on the server")));
        };

        resolved.push(ResolvedAttachment {
          filename: filename.clone(),
          kind: kind.clone(),
          content: opened.bytes,
        });
      }
    }
  }

  Ok(resolved)
}

/// Where the draft a `Message-ID` names stands in the drafts folders, the newest copy where there are two.
pub async fn find_draft(session: &MailSession, draft_id: &str) -> Result<Option<MailRef>, MailFault> {
  let wanted = bare_id(draft_id);

  if wanted.is_empty() {
    return Ok(None);
  }

  let search = Search::Header("message-id".to_owned(), wanted);

  for folder in role_folders(&folders_of(session).await?, FolderRole::Drafts) {
    let mut connection = session.folder(&folder.path).await?;
    let done = uid_search(connection.session(), &search.command()).await;
    let found = connection.settle(done)?;

    if let Some(uid) = found.into_iter().max() {
      return Ok(Some(MailRef {
        folder: folder.path,
        uid,
      }));
    }
  }

  Ok(None)
}

/// Saves the draft under the `Message-ID` it keeps, and answers where it now is. The draft it replaces, if
/// any, is deleted only after the new copy stands.
pub async fn save_draft(
  session: &MailSession,
  staging: &Path,
  draft: &Draft,
) -> Result<MailRef, MailFault> {
  let message_id = match &draft.message_id {
    Some(id) => id.clone(),
    None => format!("<{}>", new_message_id(sender_of(draft)?)),
  };
  let attachments = resolve_attachments(session, staging, &draft.attachments).await?;
  let raw =
    build_message(draft, &attachments, Purpose::Draft, Some(&message_id), chrono::Utc::now().timestamp())?;
  let folder = ensure_role_folder(session, FolderRole::Drafts).await?;
  let mut connection = session.connection().await?;
  let appended = append_landing(connection.session(), &folder, "\\Draft \\Seen", None, &raw).await;
  let landed = connection.settle(appended)?;
  let uid = match landed.and_then(|landed| landed.uids.first().copied()) {
    Some(uid) => uid,
    None => {
      let mut connection = session.folder(&folder).await?;
      let search = Search::Header("message-id".to_owned(), bare_id(&message_id));
      let done = uid_search(connection.session(), &search.command()).await;
      let found = connection.settle(done)?;
      let replaced = draft.saved.as_ref().filter(|saved| saved.folder == folder).map(|saved| saved.uid);

      found.into_iter().filter(|uid| Some(*uid) != replaced).max().ok_or_else(|| {
        Refused::rule("draft-not-placed", "the server did not say where it put the saved draft")
      })?
    }
  };

  if let Some(saved) = &draft.saved {
    discard_draft(session, saved).await?;
  }

  Ok(MailRef { folder, uid })
}

/// Deletes a draft for good. A draft is the only message the service deletes outside trash and spam, and
/// only one flagged as a draft.
pub async fn discard_draft(session: &MailSession, at: &MailRef) -> Result<(), MailFault> {
  let mut connection = session.folder(&at.folder).await?;
  let done = async {
    let found = uid_fetch(connection.session(), &[at.uid], "(UID FLAGS)").await?;
    let is_draft = found
      .first()
      .is_some_and(|fetch| fetch.flags().any(|flag| flag_name(&flag) == "\\Draft"));

    if is_draft {
      let uidplus =
        connection.session().capabilities().await.map_err(MailFault::server)?.has_str("UIDPLUS");

      store_flags(connection.session(), &[at.uid], "+", &["\\Deleted".to_owned()]).await?;
      expunge(connection.session(), &[at.uid], uidplus).await?;
    }

    Ok(())
  }
  .await;

  connection.settle(done)
}

/// The mailboxes of a saved draft's address header, those with no address left out.
fn recipients(address: Option<&Address<'_>>) -> Vec<MailAddress> {
  addresses(address).into_iter().filter(|one| !one.address.is_empty()).collect()
}

/// A saved draft, back in the shape it is written in: its headers and bodies parsed from the message itself,
/// its attachments as parts of it on the server. None where it is not there.
pub async fn open_draft(session: &MailSession, at: &MailRef) -> Result<Option<Draft>, MailFault> {
  let mut connection = session.folder(&at.folder).await?;
  let done = uid_fetch(connection.session(), &[at.uid], "(UID BODY.PEEK[])").await;
  let source = connection.settle(done)?.first().and_then(|fetch| fetch.body().map(<[u8]>::to_vec));
  let message = read_message(session, at).await?;
  let (Some(source), Some(message)) = (source, message) else {
    return Ok(None);
  };

  Ok(draft_of(&source, &message, at))
}

/// A saved draft read back from the whole message it is saved as and that message as the mailbox reads it, its
/// attachments the parts of the saved copy at `at`; its `from` is none where the message names no sender.
pub fn draft_of(source: &[u8], message: &MailMessage, at: &MailRef) -> Option<Draft> {
  let parser = MessageParser::new()
    .with_mime_headers()
    .with_address_headers()
    .with_date_headers()
    .with_message_ids()
    .header_text(HeaderName::Subject)
    .header_text(HeaderName::Other(DRAFT_KIND_HEADER.into()))
    .header_text(HeaderName::Other(DRAFT_ORIGINAL_HEADER.into()))
    .header_raw(HeaderName::DispositionNotificationTo);
  let parsed = parser.parse(source)?;
  let text_header = |name: &str| {
    parsed
      .header(HeaderName::Other(name.to_owned().into()))
      .and_then(|value| value.as_text())
      .map(str::to_owned)
  };
  let kind = match text_header(DRAFT_KIND_HEADER).as_deref() {
    Some("reply") => DraftKind::Reply,
    Some("forward") => DraftKind::Forward,
    _ => DraftKind::New,
  };
  let html = parsed
    .body_html(0)
    .map(|html| html.into_owned())
    .unwrap_or_else(|| escape_html(parsed.body_text(0).as_deref().unwrap_or("")).replace('\n', "<br>"));
  let held: Vec<Picture> = parsed
    .parts
    .iter()
    .filter_map(|part| {
      let cid = part.content_id()?.trim_start_matches('<').trim_end_matches('>').to_owned();
      let kind = part.content_type().filter(|kind| kind.ctype().eq_ignore_ascii_case("image"))?;

      Some(Picture {
        cid,
        kind: format!("image/{}", kind.subtype()?).to_lowercase(),
        content: Some(part.contents().to_vec()).filter(|content| !content.is_empty())?,
      })
    })
    .collect();
  let carried = carry(&html, |cid| picture_named(&held, cid), None);
  let ids = |value: &mail_parser::HeaderValue<'_>| -> Vec<String> {
    value
      .as_text_list()
      .map(|ids| ids.iter().map(|id| id_key(id)).collect())
      .unwrap_or_default()
  };

  Some(Draft {
    from: parsed
      .from()
      .and_then(|from| from.first())
      .and_then(|one| one.address())
      .map(str::to_lowercase),
    to: recipients(parsed.to()),
    cc: recipients(parsed.cc()),
    bcc: recipients(parsed.bcc()),
    subject: parsed.subject().unwrap_or("").to_owned(),
    html: carried.html,
    pictures: carried.pictures,
    attachments: message
      .attachments
      .iter()
      .map(|part| AttachmentRef::Part {
        folder: at.folder.clone(),
        uid: at.uid,
        part: part.part.clone(),
        filename: part.filename.clone().unwrap_or_else(|| "attachment".to_owned()),
        kind: part.kind.clone(),
        size: part.decoded_size(),
      })
      .collect(),
    receipt: parsed.header(HeaderName::DispositionNotificationTo).is_some(),
    kind,
    original: text_header(DRAFT_ORIGINAL_HEADER).map(|id| id_key(&id)),
    in_reply_to: ids(parsed.in_reply_to()).into_iter().next(),
    references: ids(parsed.references()),
    message_id: parsed.message_id().map(|id| format!("<{}>", bare_id(id))),
    saved: Some(at.clone()),
    changed_at: message.listed.date,
  })
}

/// The draft a `Message-ID` names, opened, or a 404.
pub async fn draft_named(session: &MailSession, draft_id: &str) -> Result<Draft, MailFault> {
  let Some(at) = find_draft(session, draft_id).await? else {
    return Err(Refused::not_found("no draft has that id").into());
  };

  open_draft(session, &at)
    .await?
    .ok_or_else(|| Refused::not_found("no draft has that id").into())
}

/// Saves a draft and opens it again where it now stands, so its attachments name the parts of the copy that
/// stands.
pub async fn save_and_open(
  session: &MailSession,
  staging: &Path,
  draft: &Draft,
) -> Result<Draft, MailFault> {
  let at = save_draft(session, staging, draft).await?;

  open_draft(session, &at)
    .await?
    .ok_or_else(|| MailFault::server("the saved draft could not be read back"))
}

/// The pictures a draft goes out with: those its body names, in their order, then those it spells out itself.
fn pictures(draft: &Draft) -> Vec<wire::DraftPicture> {
  let named = draft
    .pictures
    .iter()
    .map(|picture| (Some(picture.cid.clone()), picture.kind.clone(), picture.content.len()));
  let spelled = spelled_out(&draft.html).into_iter().map(|(kind, size)| (None, kind, size));

  named
    .chain(spelled)
    .enumerate()
    .map(|(index, (content_id, media_type, size))| wire::DraftPicture {
      content_id,
      name: file_name(index, &media_type),
      media_type,
      size: size as u64,
      content: None,
    })
    .collect()
}

/// The names a draft's body shows a picture by that none of its pictures has.
pub fn missing_pictures(draft: &Draft) -> Vec<String> {
  shown_names(&draft.html)
    .into_iter()
    .filter(|name| picture_named(&draft.pictures, name).is_none())
    .collect()
}

/// A draft as a member, under the account it is written from.
pub fn member(account: &str, draft: &Draft) -> wire::Draft {
  let people = |list: &[MailAddress]| list.iter().map(mailbox).collect();

  wire::Draft {
    id: draft.message_id.as_deref().map(bare_id).unwrap_or_default(),
    account_name: account.to_owned(),
    kind: draft.kind,
    from: draft.from.as_ref().map(|address| wire::Mailbox {
      name: None,
      address: address.clone(),
    }),
    to: people(&draft.to),
    cc: people(&draft.cc),
    bcc: people(&draft.bcc),
    subject: draft.subject.clone(),
    body: draft.html.clone(),
    pictures: pictures(draft),
    missing_pictures: missing_pictures(draft),
    attachments: draft
      .attachments
      .iter()
      .filter_map(|attachment| match attachment {
        AttachmentRef::Part {
          part,
          filename,
          kind,
          size,
          ..
        } => Some(wire::DraftAttachment {
          part_id: part.clone(),
          name: filename.clone(),
          media_type: kind.clone(),
          size: *size,
        }),
        AttachmentRef::Upload { .. } => None,
      })
      .collect(),
    receipt_requested: draft.receipt,
    in_reply_to: draft.in_reply_to.as_deref().map(bare_id),
    references: draft.references.iter().map(|id| bare_id(id)).collect(),
    original_id: draft.original.as_deref().map(bare_id),
    changed_at: draft.changed_at,
    revision: None,
  }
}
