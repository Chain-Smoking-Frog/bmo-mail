//! One account's work connection (`docs/mail.md`, 「Connections and the watcher」): the connection the
//! routes go through, one folder at a time. It is opened when first needed and opened again when it has
//! dropped; the watcher's connection is a separate one of its own.

use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use async_imap::extensions::idle::IdleResponse;
use async_imap::imap_proto::{MailboxDatum, Response};
use async_imap::types::{Mailbox, UnsolicitedResponse};
use async_imap::{Client, Session};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::adapters::servers::{MailAccount, MailEndpoint, MailStream, tls};
use crate::fault::MailFault;
use crate::imap::wire_name;
use crate::wire::Security;

/// An IMAP session, logged in.
pub type ImapSession = Session<Box<dyn MailStream>>;

/// The name the service gives the server where the server asks with `ID`.
const CLIENT_NAME: &str = "bmo-mail";

/// Opens one connection to a server and reads its greeting: over TLS from the first byte, upgraded with STARTTLS,
/// or plain, as the server's security says. Each step waits for the server's answer (`docs/mail.md`,
/// 「Connections and the watcher」).
pub async fn connected(endpoint: &MailEndpoint) -> Result<Client<Box<dyn MailStream>>, MailFault> {
  let tcp = endpoint.connect().await?;

  match endpoint.security {
    Security::None => greeted(Box::new(tcp)).await,
    Security::Tls => greeted(tls(tcp, &endpoint.tls_name).await?).await,
    Security::Starttls => {
      let mut plain = Client::new(tcp);

      plain.read_response().await.map_err(MailFault::server)?;
      plain.run_command_and_check_ok("STARTTLS", None).await.map_err(MailFault::server)?;

      // After STARTTLS the server greets no more; the conversation goes on over TLS.
      Ok(Client::new(tls(plain.into_inner(), &endpoint.tls_name).await?))
    }
  }
}

/// Opens one connection of an account and logs in.
pub async fn open(endpoint: &MailEndpoint, account: &MailAccount) -> Result<ImapSession, MailFault> {
  let client = connected(endpoint).await?;
  let mut session = client
    .login(&account.login, &account.password)
    .await
    .map_err(|(why, _)| MailFault::server(why))?;

  if session.capabilities().await.map_err(MailFault::server)?.has_str("ID") {
    session.id([("name", Some(CLIENT_NAME))]).await.map_err(MailFault::server)?;
  }

  Ok(session)
}

/// A client whose server's greeting has been read.
async fn greeted(stream: Box<dyn MailStream>) -> Result<Client<Box<dyn MailStream>>, MailFault> {
  let mut client = Client::new(stream);

  client.read_response().await.map_err(MailFault::server)?;

  Ok(client)
}

/// The open connection and the folder it has selected.
struct Open {
  session: ImapSession,
  mailbox: Option<Mailbox>,
  selected: Option<String>,
}

/// The work connection held for one piece of work, the folder it selected with it. A piece of work ends
/// by settling what it did, so a connection a server fault was met on is opened again by the next, as is one whose
/// work was dropped before it settled: the server may still be answering what that work asked.
pub struct Connection {
  guard: OwnedMutexGuard<Option<Open>>,
  sound: bool,
}

impl Drop for Connection {
  fn drop(&mut self) {
    if !self.sound {
      *self.guard = None;
    }
  }
}

impl Connection {
  fn open(&mut self) -> &mut Open {
    self.guard.as_mut().expect("a held connection is open")
  }

  /// The IMAP session.
  pub fn session(&mut self) -> &mut ImapSession {
    &mut self.open().session
  }

  /// Selects `path`, read from the server now: its message count and UID validity as they stand.
  pub async fn select(&mut self, path: &str) -> Result<(), MailFault> {
    let open = self.open();

    open.mailbox = None;
    open.selected = None;
    open.mailbox = Some(open.session.select(wire_name(path)).await.map_err(MailFault::server)?);
    open.selected = Some(path.to_owned());

    Ok(())
  }

  /// The folder the connection has selected, by its path.
  pub fn selected(&mut self) -> Option<String> {
    self.open().selected.clone()
  }

  /// The selected folder's UID validity, as text; empty where the server named none.
  pub fn uid_validity(&mut self) -> String {
    self
      .open()
      .mailbox
      .as_ref()
      .and_then(|mailbox| mailbox.uid_validity)
      .map(|v| v.to_string())
      .unwrap_or_default()
  }

  /// What the work came to, the connection let go of where the fault was the server's.
  pub fn settle<T>(mut self, done: Result<T, MailFault>) -> Result<T, MailFault> {
    self.sound = !matches!(done, Err(MailFault::Server(_)));

    done
  }

  /// A connection of its own, held by its one user alone: the watcher's.
  pub async fn alone(session: ImapSession) -> Self {
    let open = Open {
      session,
      mailbox: None,
      selected: None,
    };
    let guard = Arc::new(AsyncMutex::new(Some(open))).lock_owned().await;

    Self {
      guard,
      sound: false,
    }
  }

  /// The next UID the selected folder will give, as the server said when it was selected.
  pub fn uid_next(&mut self) -> u32 {
    self.open().mailbox.as_ref().and_then(|mailbox| mailbox.uid_next).unwrap_or(0)
  }

  /// Stands in `IDLE` on the selected folder until the server says something or the wait ends, and says
  /// what woke it. The connection stays selected as it was.
  pub async fn idle(&mut self, wait: Duration) -> Result<Woke, MailFault> {
    let Some(open) = self.guard.take() else {
      return Err(MailFault::server("the connection is closed"));
    };
    let Open {
      session,
      mailbox,
      selected,
    } = open;
    let mut handle = session.idle();

    handle.init().await.map_err(MailFault::server)?;

    let outcome = {
      let (waiting, _interrupt) = handle.wait_with_timeout(wait);

      waiting.await.map_err(MailFault::server)?
    };
    let woke = match outcome {
      IdleResponse::NewData(response) => Woke::of(response.parsed()),
      IdleResponse::Timeout | IdleResponse::ManualInterrupt => Woke::Quiet,
    };
    let session = handle.done().await.map_err(MailFault::server)?;

    *self.guard = Some(Open {
      session,
      mailbox,
      selected,
    });

    Ok(woke)
  }

  /// Asks the server for the selected folder's news without standing in `IDLE`, for a server that has no
  /// `IDLE`, and says what it brought.
  pub async fn poll(&mut self) -> Result<Woke, MailFault> {
    let session = self.session();

    session.noop().await.map_err(MailFault::server)?;

    let mut woke = Woke::Quiet;

    while let Ok(said) = session.unsolicited_responses.try_recv() {
      woke = woke.and(match said {
        UnsolicitedResponse::Exists(_) | UnsolicitedResponse::Recent(_) => Woke::Grown,
        UnsolicitedResponse::Expunge(_) => Woke::Changed,
        UnsolicitedResponse::Other(response) => Woke::of(response.parsed()),
        _ => Woke::Quiet,
      });
    }

    Ok(woke)
  }
}

/// What the server said of the folder a connection watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woke {
  /// Nothing: the wait ran out.
  Quiet,
  /// A flag changed, or a message went.
  Changed,
  /// The folder grew.
  Grown,
}

impl Woke {
  fn of(response: &Response<'_>) -> Self {
    match response {
      Response::MailboxData(MailboxDatum::Exists(_) | MailboxDatum::Recent(_)) => Self::Grown,
      Response::Expunge(_) | Response::Vanished { .. } | Response::Fetch(..) => Self::Changed,
      _ => Self::Quiet,
    }
  }

  /// The more telling of two: the folder growing says the most.
  fn and(self, other: Self) -> Self {
    match (self, other) {
      (Self::Grown, _) | (_, Self::Grown) => Self::Grown,
      (Self::Changed, _) | (_, Self::Changed) => Self::Changed,
      _ => Self::Quiet,
    }
  }
}

/// One account's work connection, one piece of work at a time.
pub struct MailSession {
  pub endpoint: MailEndpoint,
  pub account: MailAccount,
  open: Arc<AsyncMutex<Option<Open>>>,
}

impl Debug for MailSession {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter
      .debug_struct("MailSession")
      .field("account", &self.account)
      .finish_non_exhaustive()
  }
}

impl MailSession {
  /// The work connection of an account, opened when it is first needed.
  pub fn new(endpoint: MailEndpoint, account: MailAccount) -> Self {
    Self {
      endpoint,
      account,
      open: Arc::new(AsyncMutex::new(None)),
    }
  }

  /// The connection held for this caller alone, opened now if it is not, with no folder chosen for the
  /// work: listing folders, asking a folder's state.
  pub async fn connection(&self) -> Result<Connection, MailFault> {
    let mut guard = Arc::clone(&self.open).lock_owned().await;

    if guard.is_none() {
      let session = open(&self.endpoint, &self.account).await?;

      *guard = Some(Open {
        session,
        mailbox: None,
        selected: None,
      });
    }

    Ok(Connection {
      guard,
      sound: false,
    })
  }

  /// The connection held for this caller alone with the folder selected. Selecting it reads it up to date:
  /// the server takes mail that arrived since into a connection's view only at a command, so without that
  /// the first search after new mail would miss it.
  pub async fn folder(&self, path: &str) -> Result<Connection, MailFault> {
    let mut connection = self.connection().await?;

    match connection.select(path).await {
      Ok(()) => Ok(connection),
      Err(why) => connection.settle(Err(why)),
    }
  }

  /// A read through the work connection, asked once more on a connection opened again where the server's side
  /// failed it: a piece of work that meets a server fault lets its connection go, so the second asking opens a
  /// fresh one. The journal says so; a second failure is the read's answer. Only a read is asked twice, since a
  /// write that failed may still have taken.
  pub async fn read_twice<T, F>(&self, read: impl Fn() -> F) -> Result<T, MailFault>
  where
    F: Future<Output = Result<T, MailFault>>,
  {
    match read().await {
      Err(MailFault::Server(why)) => {
        eprintln!(
          "mail {}: a read on the work connection failed ({why}); opening the connection again for one more try",
          self.account.address
        );

        read().await
      }
      done => done,
    }
  }

  /// Logs the connection out, or drops it where it will not.
  pub async fn close(&self) {
    let open = self.open.lock().await.take();

    if let Some(mut open) = open {
      let _ = open.session.logout().await;
    }
  }
}
