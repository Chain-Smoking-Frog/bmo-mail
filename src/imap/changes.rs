//! Changing the messages of one mailbox (`docs/mail.md`, 「Where each piece of state lives」): their flags, the
//! folder they stand in, deletion for good and a whole folder marked read.

use crate::fault::MailFault;
use crate::http::Refused;
use crate::imap::folders::folders_of;
use crate::imap::moved_in::begin_move_in;
use crate::imap::search::Search;
use crate::imap::session::{Connection, MailSession};
use crate::imap::{
  Landed, expunge, quoted, run_landing, store_flags, uid_fetch, uid_search, uid_set, wire_name,
};
use crate::labels::label_id_of;
use crate::mail::{FolderRole, MailRef};

/// The system flags and keywords a request may set or clear. A label's keyword is the other thing a request
/// may set, and is checked by its own form.
pub const SETTABLE: [&str; 7] =
  ["\\Seen", "\\Flagged", "\\Answered", "$Forwarded", "$Junk", "$NotJunk", "$MDNSent"];

/// Whether a request may set or clear the flag.
pub fn settable_flag(flag: &str) -> bool {
  SETTABLE.contains(&flag) || label_id_of(flag).is_some()
}

/// Sets and clears flags on one message.
pub async fn change_flags(
  session: &MailSession,
  at: &MailRef,
  add: &[String],
  remove: &[String],
) -> Result<(), MailFault> {
  let mut connection = session.folder(&at.folder).await?;
  let done = async {
    store_flags(connection.session(), &[at.uid], "+", add).await?;
    store_flags(connection.session(), &[at.uid], "-", remove).await
  }
  .await;

  connection.settle(done)
}

/// Sets the flags `add` names on a message and takes those `remove` names off, leaving every other flag as it
/// is; the route has judged each one settable. Answers whether the message is there.
pub async fn change_held_flags(
  session: &MailSession,
  at: &MailRef,
  add: &[String],
  remove: &[String],
) -> Result<bool, MailFault> {
  let mut connection = session.folder(&at.folder).await?;
  let done = async {
    let found = uid_fetch(connection.session(), &[at.uid], "(UID FLAGS)").await?;

    if found.is_empty() {
      return Ok(false);
    }

    store_flags(connection.session(), &[at.uid], "+", add).await?;
    store_flags(connection.session(), &[at.uid], "-", remove).await?;

    Ok(true)
  }
  .await;

  connection.settle(done)
}

/// Moves messages of the selected folder into another, and says where they landed where the server said. A
/// server without `MOVE` has it done by copy, flag and expunge.
pub async fn move_uids(
  connection: &mut Connection,
  uids: &[u32],
  destination: &str,
) -> Result<Option<Landed>, MailFault> {
  let capabilities = connection.session().capabilities().await.map_err(MailFault::server)?;
  let target = quoted(&wire_name(destination));

  if capabilities.has_str("MOVE") {
    return run_landing(connection.session(), &format!("UID MOVE {} {target}", uid_set(uids))).await;
  }

  let landed = run_landing(connection.session(), &format!("UID COPY {} {target}", uid_set(uids))).await?;

  store_flags(connection.session(), uids, "+", &["\\Deleted".to_owned()]).await?;
  expunge(connection.session(), uids, capabilities.has_str("UIDPLUS")).await?;

  Ok(landed)
}

/// Moves one message into another folder, and answers where it now stands: where the server said it landed,
/// else where its `Message-ID` finds it there, else nowhere known. A move into the inbox is noted with where
/// the message landed, so the watcher does not take it for new mail.
pub async fn move_message(
  session: &MailSession,
  at: &MailRef,
  message_id: Option<&str>,
  destination: &str,
) -> Result<Option<MailRef>, MailFault> {
  let mut noted = (destination == "INBOX").then(|| begin_move_in(&session.account.address));
  let mut connection = session.folder(&at.folder).await?;
  let done = move_uids(&mut connection, &[at.uid], destination).await;
  let landed = connection.settle(done)?;
  let uid = landed.as_ref().and_then(|landed| landed.uids.first().copied());

  if let Some(noted) = noted.as_mut() {
    noted.landed(landed);
  }

  if let Some(uid) = uid {
    return Ok(Some(MailRef {
      folder: destination.to_owned(),
      uid,
    }));
  }

  let Some(message_id) = message_id else {
    return Ok(None);
  };
  let mut connection = session.folder(destination).await?;
  let search = Search::Header("message-id".to_owned(), message_id.to_owned());
  let done = uid_search(connection.session(), &search.command()).await;
  let found = connection.settle(done)?;

  Ok(found.into_iter().max().map(|uid| MailRef {
    folder: destination.to_owned(),
    uid,
  }))
}

/// Deletion for good, which only the junk and the trash folders allow.
pub async fn delete_forever(session: &MailSession, at: &MailRef) -> Result<(), MailFault> {
  let folders = folders_of(session).await?;
  let role = folders.iter().find(|one| one.path == at.folder).and_then(|one| one.role);

  if role != Some(FolderRole::Junk) && role != Some(FolderRole::Trash) {
    return Err(Refused::rule("outside-trash", "a message to delete is not in spam or trash").into());
  }

  let mut connection = session.folder(&at.folder).await?;
  let done = async {
    let found = uid_fetch(connection.session(), &[at.uid], "(UID)").await?;

    if found.is_empty() {
      return Err(Refused::not_found("no message has that id").into());
    }

    let uidplus = connection.session().capabilities().await.map_err(MailFault::server)?.has_str("UIDPLUS");

    store_flags(connection.session(), &[at.uid], "+", &["\\Deleted".to_owned()]).await?;
    expunge(connection.session(), &[at.uid], uidplus).await
  }
  .await;

  connection.settle(done)
}

/// Marks every message of a folder read, or every one unread.
pub async fn mark_folder(session: &MailSession, path: &str, read: bool) -> Result<(), MailFault> {
  let mut connection = session.folder(path).await?;
  let done = async {
    let uids = uid_search(connection.session(), if read { "UNSEEN" } else { "SEEN" }).await?;

    store_flags(connection.session(), &uids, if read { "+" } else { "-" }, &["\\Seen".to_owned()]).await
  }
  .await;

  connection.settle(done)
}
