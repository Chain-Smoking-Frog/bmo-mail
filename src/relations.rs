//! Who reaches what the service keeps (`docs/mail.md`, 「Who reaches what」): the platform's relations, each a
//! sumida tuple the account service keeps and answers (bmo-web's `docs/accounts.md`, 「Relations」). A mail
//! account and a person's own server are each an object of their own, `mail/account:<id>` and
//! `mail/server:<id>`; a person or an organisation unit reaches one by holding `owner` or `member` on it, and
//! changes or removes one by holding `owner`; removing an owner for good takes `admin` on each of theirs. The
//! files of this machine are the object `mail/machine:files`, reached by holding `editor` on it. The service writes the owner relation of
//! what it keeps and removes every relation of what it forgets; it keeps no rule of its own of who reaches what,
//! and nobody passes a check here by any standing but a relation the account service answers.

use axum::http::StatusCode;
use sqlx::SqlitePool;

use crate::clients::Failure;
use crate::clients::account_service::{AccountService, Relation};
use crate::declared;
use crate::http::{FORBIDDEN, UPSTREAM_FAILED};
use crate::routes::requests::{Asked, MailFault};
use crate::servers::own_key;
use crate::settings::Settings;

/// The relation of whoever owns an object.
pub const OWNER: &str = "owner";
/// The relation of whoever an object belongs to besides its owner: a person or a unit using it.
pub const MEMBER: &str = "member";
/// The relation of whoever governs an object.
pub const ADMIN: &str = "admin";
/// The relation of whoever may change an object, an owner and a governor among them.
pub const EDITOR: &str = "editor";
/// The relation of whoever may read an object.
pub const VIEWER: &str = "viewer";
/// Acting for a person, on `mail/user:<id>`.
pub const ACT_FOR: &str = "act_for";

/// The object the files of the machine this service runs on are.
pub const MACHINE_FILES: &str = "mail/machine:files";

/// The object the event stream is, which the platform reads for the console's notices.
pub const STREAM_EVENTS: &str = "mail/stream:events";

/// The platform's own subject, which holds `owner` alone on an object the platform keeps for no person.
const PLATFORM: &str = "system:root";

/// A mail account as an object.
pub fn account_object(id: i64) -> String {
  format!("mail/account:{id}")
}

/// A person's own server as an object.
pub fn server_object(id: i64) -> String {
  format!("mail/server:{id}")
}

/// The subject an owner key names: `user:<id>` for a key that is an account's id, the whole number the account
/// service names a person by; none for any other key, which holds no relation.
pub fn subject(key: &str) -> Option<String> {
  let digits = !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_digit());

  digits.then(|| format!("user:{key}"))
}

/// How a person stands to an object they may reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hold {
  /// They own it.
  Owner,
  /// It belongs to them, or to a unit they stand in, besides its owner.
  Member,
  /// Neither: it is not theirs to reach.
  Nothing,
}

impl Hold {
  /// Whether they reach it.
  pub fn reaches(self) -> bool {
    self != Self::Nothing
  }
}

/// The account service not answering a relation, said in the log and answered 502.
fn unanswered(why: &Failure) -> MailFault {
  eprintln!("mail: the account service did not answer a relation: {why}");

  Asked::new(StatusCode::BAD_GATEWAY, UPSTREAM_FAILED, "the account service did not answer").into()
}

/// The account service as the relations are asked of it, where the settings name one.
#[derive(Clone)]
pub struct Relations {
  account_service: Option<AccountService>,
}

impl std::fmt::Debug for Relations {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter
      .debug_struct("Relations")
      .field("named", &self.account_service.is_some())
      .finish()
  }
}

impl Relations {
  /// The account service the settings name, or none.
  pub fn new(settings: &Settings) -> Self {
    Self {
      account_service: AccountService::new(&settings.account_service)
        .ok()
        .map(|service| service.keyed(declared::own_key(settings).ok())),
    }
  }

  /// Whether the settings name an account service.
  pub fn named(&self) -> bool {
    self.account_service.is_some()
  }

  /// The account service, refused 503 where the settings name none, since nobody's relation can be asked then.
  fn service(&self) -> Result<&AccountService, MailFault> {
    self.account_service.as_ref().ok_or_else(|| {
      Asked::not_ready(
        "the settings name no account service, so nobody's relation to what the service keeps is known",
      )
      .into()
    })
  }

  /// How the person an owner key names stands to each object, in the order given.
  pub async fn holds(&self, key: &str, objects: &[String]) -> Result<Vec<Hold>, MailFault> {
    let service = self.service()?;
    let Some(subject) = subject(key) else {
      return Ok(vec![Hold::Nothing; objects.len()]);
    };
    let checks: Vec<Relation> = objects
      .iter()
      .flat_map(|object| {
        [OWNER, MEMBER].map(|relation| Relation {
          subject: subject.clone(),
          relation,
          object: object.clone(),
        })
      })
      .collect();
    let allowed = service.check(&checks).await.map_err(|why| unanswered(&why))?;

    Ok(
      allowed
        .chunks(2)
        .map(|pair| match pair {
          [true, _] => Hold::Owner,
          [false, true] => Hold::Member,
          _ => Hold::Nothing,
        })
        .collect(),
    )
  }

  /// How the person an owner key names stands to one object.
  pub async fn hold(&self, key: &str, object: &str) -> Result<Hold, MailFault> {
    let held = self.holds(key, &[object.to_owned()]).await?;

    Ok(held.first().copied().unwrap_or(Hold::Nothing))
  }

  /// Whether the person an owner key names holds `relation` on `object`.
  pub async fn holds_relation(
    &self,
    key: &str,
    relation: &'static str,
    object: &str,
  ) -> Result<bool, MailFault> {
    let service = self.service()?;
    let Some(subject) = subject(key) else {
      return Ok(false);
    };
    let check = Relation {
      subject,
      relation,
      object: object.to_owned(),
    };
    let allowed = service.check(&[check]).await.map_err(|why| unanswered(&why))?;

    Ok(allowed.first().copied().unwrap_or(false))
  }

  /// What the account service answers of the unit `key` belongs to (`AccountService::caller_holds`).
  pub async fn caller_holds(
    &self,
    key: &str,
    relation: &'static str,
    object: &str,
    acting_for: Option<&str>,
  ) -> Result<bool, MailFault> {
    let service = self.service()?;

    service
      .caller_holds(key, relation, object, acting_for)
      .await
      .map_err(|why| unanswered(&why))
  }

  /// Whether the account service says the platform's own subject views the event stream.
  pub async fn platform_views_events(&self) -> Result<bool, MailFault> {
    let service = self.service()?;
    let check = Relation {
      subject: PLATFORM.to_owned(),
      relation: VIEWER,
      object: STREAM_EVENTS.to_owned(),
    };
    let allowed = service.check(&[check]).await.map_err(|why| unanswered(&why))?;

    Ok(allowed.first().copied().unwrap_or(false))
  }

  /// Writes the platform's own subject the owner of the event stream, which holds the viewer relation the
  /// console's read of the stream is checked by.
  async fn own_events(&self) -> Result<(), MailFault> {
    let relation = Relation {
      subject: PLATFORM.to_owned(),
      relation: OWNER,
      object: STREAM_EVENTS.to_owned(),
    };

    self.service()?.write(&relation).await.map_err(|why| unanswered(&why))
  }

  /// Writes the person an owner key names the owner of an object; refused 403 for a key that names no person.
  pub async fn own(&self, key: &str, object: &str) -> Result<(), MailFault> {
    let service = self.service()?;
    let subject = subject(key).ok_or_else(no_person)?;
    let relation = Relation {
      subject,
      relation: OWNER,
      object: object.to_owned(),
    };

    service.write(&relation).await.map_err(|why| unanswered(&why))
  }

  /// Removes the owner relation the person an owner key holds on an object, as the object is held by another.
  pub async fn disown(&self, key: &str, object: &str) -> Result<(), MailFault> {
    let service = self.service()?;
    let Some(subject) = subject(key) else {
      return Ok(());
    };
    let relation = Relation {
      subject,
      relation: OWNER,
      object: object.to_owned(),
    };

    service.remove(&relation).await.map_err(|why| unanswered(&why))
  }

  /// Removes every relation written on an object, as it is forgotten.
  pub async fn forget(&self, object: &str) -> Result<(), MailFault> {
    let service = self.service()?;

    for relation in [OWNER, MEMBER, ADMIN, EDITOR, VIEWER] {
      let holders = service.holders(relation, object).await.map_err(|why| unanswered(&why))?;

      for subject in holders {
        let held = Relation {
          subject,
          relation,
          object: object.to_owned(),
        };

        service.remove(&held).await.map_err(|why| unanswered(&why))?;
      }
    }

    Ok(())
  }
}

/// The refusal of a relation for an owner key that names no person.
pub fn no_person() -> MailFault {
  Asked::new(
    StatusCode::FORBIDDEN,
    FORBIDDEN,
    "the owner key names no person the account service knows",
  )
  .who_may("a person of the account service, named by their account's id in Owner-Key")
  .next("Act as a signed-in person of the account service.")
  .into()
}

/// What a settling pass met: how many objects it related, and how many wait because their key names no person.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Settled {
  pub related: usize,
  pub unrelated: usize,
}

/// One object the store files under a key whose owner relation is not the one written: its table, id, the key
/// it is filed under and the key last related to it.
struct Pending {
  table: &'static str,
  id: i64,
  object: String,
  key: String,
  related_to: Option<String>,
}

impl Relations {
  /// Removes every relation of each account forgotten before `before`, in epoch milliseconds, and its mark: an
  /// account's relations outlive it for as long as its events stand in the window, so whoever reached it still
  /// reads that it went. A failure of the account service stops the sweep, which the next one takes up.
  pub async fn sweep(&self, pool: &SqlitePool, before: i64) -> Result<usize, MailFault> {
    self.service()?;

    let departed: Vec<String> = sqlx::query_scalar("SELECT object FROM departed WHERE at < ? ORDER BY at")
      .bind(before)
      .fetch_all(pool)
      .await?;

    for object in &departed {
      self.forget(object).await?;
      sqlx::query("DELETE FROM departed WHERE object = ?").bind(object).execute(pool).await?;
    }

    Ok(departed.len())
  }

  /// Writes the platform's owner relation on the event stream, then the owner relation of every account and own
  /// server the store files under a key other than the one
  /// last related to it — one kept before the relations stood, or one the accounts file imported — removing the
  /// earlier key's, and records the key it wrote. The store records no person beside an owner, so it writes no
  /// `member` relation. A key that names no person is left
  /// unrelated and counted; a failure of the account service stops the pass, which the next one takes up.
  pub async fn settle(&self, pool: &SqlitePool) -> Result<Settled, MailFault> {
    self.service()?;
    self.own_events().await?;

    let accounts: Vec<(i64, String, Option<String>)> =
      sqlx::query_as("SELECT id, owner, related_to FROM accounts WHERE related_to IS NOT owner")
        .fetch_all(pool)
        .await?;
    let servers: Vec<(i64, String, Option<String>)> =
      sqlx::query_as("SELECT id, holder, related_to FROM servers").fetch_all(pool).await?;
    let accounts = accounts.into_iter().map(|(id, key, related_to)| Pending {
      table: "accounts",
      id,
      object: account_object(id),
      key,
      related_to,
    });
    let servers = servers.into_iter().filter_map(|(id, holder, related_to)| {
      let key = own_key(&holder)?.to_owned();

      (related_to.as_deref() != Some(key.as_str())).then(|| Pending {
        table: "servers",
        id,
        object: server_object(id),
        key,
        related_to,
      })
    });
    let mut settled = Settled::default();

    for pending in accounts.chain(servers) {
      if subject(&pending.key).is_none() {
        settled.unrelated += 1;
        continue;
      }

      if let Some(earlier) = &pending.related_to {
        self.disown(earlier, &pending.object).await?;
      }

      self.own(&pending.key, &pending.object).await?;
      sqlx::query(&format!("UPDATE {} SET related_to = ? WHERE id = ?", pending.table))
        .bind(&pending.key)
        .bind(pending.id)
        .execute(pool)
        .await?;
      settled.related += 1;
    }

    Ok(settled)
  }
}
