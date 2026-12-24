//! The turns a draft's writes take (`docs/api.md`, 「Writing」): whatever reads a draft and then writes, removes or
//! sends what it read holds that draft's turn throughout, so nothing comes between, and no other draft waits for it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::members::bare_id;

/// The account's id and the draft's `Message-ID` without angle brackets.
type DraftKey = (i64, String);

/// The turns held or waited for; one nobody holds or waits for is swept as the next is taken.
#[derive(Debug, Default)]
pub struct DraftTurns {
  turns: Mutex<HashMap<DraftKey, Weak<AsyncMutex<()>>>>,
}

impl DraftTurns {
  /// Waits for the draft's turn, which lasts until the guard is dropped, by a request that failed or was cut off too.
  pub async fn take(&self, account: i64, draft_id: &str) -> OwnedMutexGuard<()> {
    self.turn(account, draft_id).lock_owned().await
  }

  fn turn(&self, account: i64, draft_id: &str) -> Arc<AsyncMutex<()>> {
    let mut turns = self.turns.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    turns.retain(|_, turn| turn.strong_count() > 0);

    let kept = turns.entry((account, bare_id(draft_id))).or_default();

    kept.upgrade().unwrap_or_else(|| {
      let turn = Arc::default();

      *kept = Arc::downgrade(&turn);
      turn
    })
  }
}
