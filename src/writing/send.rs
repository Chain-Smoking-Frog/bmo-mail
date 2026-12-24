//! Sending (`docs/mail.md`, 「Writing」): a send waits in the service for the account's undo span while it can
//! still be taken back, then the account's mailbox sends the draft and the recipients become known addresses.
//! A service that stops while a send waits leaves the draft where it was, never a message half sent.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rand::RngCore;
use tokio::task::AbortHandle;

use crate::accounts::Account;
use crate::adapters::Mailbox;
use crate::fault::MailFault;
use crate::http::{Refused, Standing};
use crate::wire::{Send, SendState};
use crate::writing::addresses::record_addresses;
use crate::writing::agreed::Agreed;
use crate::writing::compose::sender_of;

/// The kind of the event a send's change makes.
pub const SEND_CHANGED: &str = "send.changed";
/// How long a sent or cancelled send is kept for a reader to ask about.
const SETTLED_KEPT: Duration = Duration::from_secs(60);
/// How long a failed send is kept: nothing else tells a caller that asks later why the draft did not go.
const FAILED_KEPT: Duration = Duration::from_secs(60 * 60);

/// A send kept in the service: the account it is of, where it stands, and its timer while it still waits.
struct Held {
  account: i64,
  send: Send,
  timer: Option<AbortHandle>,
}

/// The sends kept.
#[derive(Default)]
pub struct Sends {
  held: Mutex<HashMap<String, Held>>,
}

impl std::fmt::Debug for Sends {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.debug_struct("Sends").finish_non_exhaustive()
  }
}

fn held(sends: &Sends) -> std::sync::MutexGuard<'_, HashMap<String, Held>> {
  sends.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Sends {
  /// A send of the account as it stands; none once it has long ended.
  pub fn send(&self, account: i64, id: &str) -> Option<Send> {
    held(self)
      .get(id)
      .filter(|entry| entry.account == account)
      .map(|entry| entry.send.clone())
  }

  /// Takes a send back while it waits: the send as it now stands, cancelled; a conflict where it has already
  /// gone, and none where the account has no such send.
  pub fn cancel(&self, account: i64, id: &str) -> Option<Result<Send, Refused>> {
    let mut held = held(self);
    let entry = held.get_mut(id).filter(|entry| entry.account == account)?;
    let Some(timer) = entry.timer.take() else {
      return Some(Err(Refused::conflict("the send has already gone")));
    };

    timer.abort();
    entry.send.state = SendState::Cancelled;

    Some(Ok(entry.send.clone()))
  }

  /// Takes back every send of the account still waiting, and forgets every send of it, as the account is
  /// removed; their drafts stay.
  pub fn cancel_account(&self, account: i64) {
    let mut held = held(self);

    for entry in held.values_mut().filter(|entry| entry.account == account) {
      if let Some(timer) = entry.timer.take() {
        timer.abort();
      }
    }

    held.retain(|_, entry| entry.account != account);
  }

  /// Keeps how a send ended, and answers it.
  fn settle(&self, id: &str, ended: &Result<(), MailFault>) -> Option<Send> {
    let mut held = held(self);
    let entry = held.get_mut(id)?;
    let fault = ended.as_ref().err();

    entry.send.state = if fault.is_some() { SendState::Failed } else { SendState::Sent };
    entry.send.failure = fault.map(MailFault::to_string);
    entry.send.failure_code = fault.map(|fault| fault.code().to_owned());

    Some(entry.send.clone())
  }
}

fn random_hex(bytes: usize) -> String {
  let mut random = vec![0u8; bytes];

  rand::rng().fill_bytes(&mut random);
  random.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A send of the draft a `Message-ID` names: it waits until `send_at`, and then goes. A draft that is not there,
/// is no longer what was agreed on, has no recipient or no From header, or shows a missing picture not agreed to,
/// is refused before anything waits; what was agreed on is held against the draft again as it goes.
pub async fn queue_send(
  standing: Arc<Standing>,
  mailbox: Arc<dyn Mailbox>,
  account: &Account,
  draft_id: &str,
  send_at: i64,
  agreed: Agreed,
) -> Result<Send, MailFault> {
  let draft = mailbox.draft(draft_id).await?;

  if let Some(expected) = &agreed.revision {
    expected.check(&mailbox.revision(&draft).await?)?;
  }

  if draft.to.len() + draft.cc.len() + draft.bcc.len() == 0 {
    return Err(Refused::rule("no-recipients", "a message to send has no recipient").into());
  }

  sender_of(&draft)?;
  agreed.check_pictures(&draft)?;

  let id = random_hex(9);
  let send = Send {
    id: id.clone(),
    account_name: account.name.clone(),
    draft_id: draft_id.to_owned(),
    state: SendState::Waiting,
    send_at,
    failure: None,
    failure_code: None,
  };

  held(&standing.sends).insert(
    id.clone(),
    Held {
      account: account.id,
      send: send.clone(),
      timer: None,
    },
  );

  let task = {
    let standing = Arc::clone(&standing);
    let id = id.clone();
    let draft_id = draft_id.to_owned();
    let account = account.clone();
    let wait =
      Duration::from_millis(u64::try_from(send_at - chrono::Utc::now().timestamp_millis()).unwrap_or(0));

    tokio::spawn(async move {
      tokio::time::sleep(wait).await;

      // The wait has ended: from here the send can no longer be taken back.
      let fired = held(&standing.sends).get_mut(&id).and_then(|entry| entry.timer.take()).is_some();

      if !fired {
        return;
      }

      let gone = {
        let _turn = standing.draft_turns.take(account.id, &draft_id).await;

        mailbox.send_draft(&draft_id, &agreed).await
      };
      let sent = match gone {
        Ok(recipients) => {
          let now = chrono::Utc::now().timestamp_millis();

          record_addresses(standing.store.pool(), &account.store_key(), &account.address, &recipients, now)
            .await
        }
        Err(fault) => Err(fault),
      };
      let kept = if sent.is_ok() { SETTLED_KEPT } else { FAILED_KEPT };

      if let Some(send) = standing.sends.settle(&id, &sent) {
        standing.events.publish(SEND_CHANGED, (&account).into(), &send).await;
      }

      tokio::time::sleep(kept).await;
      held(&standing.sends).remove(&id);
    })
  };

  if let Some(entry) = held(&standing.sends).get_mut(&id) {
    entry.timer = Some(task.abort_handle());
  }

  Ok(send)
}

/// Forgets a cancelled send once a reader has had its while to ask about it.
pub fn forget_later(standing: Arc<Standing>, id: String) {
  tokio::spawn(async move {
    tokio::time::sleep(SETTLED_KEPT).await;
    held(&standing.sends).remove(&id);
  });
}
