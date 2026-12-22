//! What every mail route stands on (`docs/api.md`, 「Keys」, 「Refusals」): the account the path names among those the caller reaches
//! and its mailbox, and the checks of a request's values.

use std::future::Future;
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::Response;

use crate::accounts::Account;
use crate::adapters::Mailbox;
use crate::fault::MailFault;
use crate::http::{Call, FORBIDDEN, Refused, Standing};
use crate::keys::message_ref;
use crate::mail::MailRef;
use crate::relations::{Hold, account_object};

/// What a route's work on an account stands on.
pub struct MailContext {
  /// What the service stands on.
  pub standing: Arc<Standing>,
  pub account: Account,
  /// The account's mailbox, which its adapter opened.
  pub mailbox: Arc<dyn Mailbox>,
}

impl MailContext {
  /// The account's name, as every member under it carries it.
  pub fn name(&self) -> &str {
    &self.account.name
  }

  /// The key the store holds the account's rows under.
  pub fn key(&self) -> String {
    self.account.store_key()
  }
}

/// Every account the person an owner key names reaches, with how they hold it: those they own first, then those
/// that belong to them or a unit of theirs, each in the order of the store (`docs/mail.md`, 「Who reaches
/// what」).
pub async fn reached_accounts(standing: &Standing, key: &str) -> Result<Vec<(Account, Hold)>, MailFault> {
  let accounts = standing.accounts.all().await?;

  held(standing, key, accounts).await
}

/// The accounts among `accounts` the person an owner key reaches, owned first.
async fn held(
  standing: &Standing,
  key: &str,
  accounts: Vec<Account>,
) -> Result<Vec<(Account, Hold)>, MailFault> {
  let objects: Vec<String> = accounts.iter().map(|account| account_object(account.id)).collect();
  let holds = standing.relations.holds(key, &objects).await?;
  let mut reached: Vec<(Account, Hold)> =
    accounts.into_iter().zip(holds).filter(|(_, hold)| hold.reaches()).collect();

  reached.sort_by_key(|(_, hold)| *hold);

  Ok(reached)
}

/// The account the path's `accountName` names among those the caller reaches, one they own before one that
/// belongs to them, with how they hold it. An account that does not stand, or that they do not reach, is 404.
async fn named_account(call: &mut Call) -> Result<(Account, Hold), Refused> {
  let owner = call.owner()?;
  let name = call.key("accountName").await?;
  let standing = Arc::clone(call.standing());
  let accounts = standing.accounts.named(&name).await?;

  held(&standing, &owner, accounts)
    .await?
    .into_iter()
    .next()
    .ok_or_else(|| Refused::not_found("no account has that name"))
}

/// The account the path's `accountName` names among those the caller reaches; 404 where they reach none.
pub async fn reached_account(call: &mut Call) -> Result<Account, Refused> {
  Ok(named_account(call).await?.0)
}

/// The account the path's `accountName` names, which the caller owns: 404 where they reach none of that name,
/// 403 where the one they reach only belongs to them.
pub async fn owned_account(call: &mut Call) -> Result<Account, Refused> {
  match named_account(call).await? {
    (account, Hold::Owner) => Ok(account),
    _ => Err(
      Refused::new(StatusCode::FORBIDDEN, FORBIDDEN, "only the account's owner changes or removes it")
        .who_may("the account's owner")
        .next("Ask the account's owner to make the change."),
    ),
  }
}

/// The route's work on an account the caller reaches that its path's `accountName` names, through the account's
/// mailbox. An account that does not stand, or that the caller does not reach, is 404; a fault of the request is refused under its
/// code and a fault of the mail server is a 502.
pub async fn with_account<Work, Done>(call: &mut Call, work: Work) -> Result<Response, Refused>
where
  Work: FnOnce(MailContext) -> Done,
  Done: Future<Output = Result<Response, MailFault>>,
{
  let account = reached_account(call).await?;
  let standing = Arc::clone(call.standing());
  let mailbox = standing.mailboxes.of(&account, &standing.context())?;

  work(MailContext {
    standing,
    account,
    mailbox,
  })
  .await
  .map_err(Refused::from)
}

/// The message a message id names, or 404.
pub fn message_at(id: &str) -> Result<MailRef, Refused> {
  message_ref(id).ok_or_else(|| Refused::not_found("no message has that id"))
}

/// Whether a text has the shape `<local>@<domain>`, neither part holding `@`, a space or an angle bracket.
pub fn address_shaped(address: &str) -> bool {
  let plain = |part: &str| {
    !part.is_empty() && !part.chars().any(|c| c == '@' || c == '<' || c == '>' || c.is_whitespace())
  };

  address.split_once('@').is_some_and(|(local, domain)| plain(local) && plain(domain))
}

/// A label's colour, as a screen picks it: `#` and six hex digits and nothing else, since a screen writes it
/// into its own styles; kept in lower case.
pub fn colour_of(colour: &str) -> Result<String, Refused> {
  let digits = colour.strip_prefix('#').unwrap_or("");

  if digits.len() == 6 && digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
    Ok(colour.to_lowercase())
  } else {
    Err(Refused::bad_request("a colour is not # and six hex digits"))
  }
}

/// A text on one line: each run of line breaks in it becomes one space.
pub fn one_line(text: &str) -> String {
  let mut line = String::with_capacity(text.len());
  let mut breaking = false;

  for c in text.chars() {
    if c == '\r' || c == '\n' {
      if !breaking {
        line.push(' ');
      }

      breaking = true;
    } else {
      line.push(c);
      breaking = false;
    }
  }

  line
}
