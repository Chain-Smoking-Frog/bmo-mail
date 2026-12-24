//! The work connection of an IMAP account (`docs/mail.md`, 「Connections and the watcher」) against a stand-in that
//! speaks no more of IMAP than signing in and selecting a folder.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bmo_mail::adapters::servers::{MailAccount, MailEndpoint};
use bmo_mail::imap::session::MailSession;
use bmo_mail::wire::{Security, ServerAuth};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

/// One conversation: every command is answered, but a `SELECT` where it is `silent`, which it tells of.
async fn serve(stream: TcpStream, silent: bool, selecting: Arc<Notify>) {
  let mut reader = BufReader::new(stream);
  let mut line = String::new();

  reader.get_mut().write_all(b"* OK ready\r\n").await.expect("the greeting is written");

  while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
    let mut words = line.split_whitespace();
    let (tag, command) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());

    if command == "SELECT" && silent {
      selecting.notify_one();
    } else {
      let data = match command {
        "CAPABILITY" => "* CAPABILITY IMAP4rev1\r\n",
        "SELECT" => "* 3 EXISTS\r\n",
        _ => "",
      };

      if reader.get_mut().write_all(format!("{data}{tag} OK done\r\n").as_bytes()).await.is_err() {
        return;
      }
    }

    line.clear();
  }
}

#[tokio::test]
async fn work_cut_off_in_the_middle_of_a_command_leaves_the_next_a_connection_that_answers() {
  let listener = TcpListener::bind("127.0.0.1:0").await.expect("the stand-in listens");
  let port = listener.local_addr().expect("the address is known").port();
  let selecting = Arc::new(Notify::new());
  let opened = Arc::new(AtomicUsize::new(0));
  let (telling, counting) = (Arc::clone(&selecting), Arc::clone(&opened));

  tokio::spawn(async move {
    while let Ok((stream, _)) = listener.accept().await {
      let silent = counting.fetch_add(1, Ordering::SeqCst) == 0;

      tokio::spawn(serve(stream, silent, Arc::clone(&telling)));
    }
  });

  let endpoint = MailEndpoint {
    host: "127.0.0.1".to_owned(),
    port,
    security: Security::None,
    tls_name: "127.0.0.1".to_owned(),
    auth: ServerAuth::Password,
  };
  let account = MailAccount {
    address: "box@example.com".to_owned(),
    login: "box".to_owned(),
    password: "secret".to_owned(),
  };
  let session = Arc::new(MailSession::new(endpoint, account));
  let cut = {
    let session = Arc::clone(&session);

    tokio::spawn(async move { session.folder("INBOX").await.map(drop) })
  };

  tokio::time::timeout(Duration::from_secs(20), selecting.notified())
    .await
    .expect("the folder is asked for in time");
  cut.abort();
  assert!(cut.await.is_err_and(|why| why.is_cancelled()));

  let mut next = tokio::time::timeout(Duration::from_secs(20), session.folder("INBOX"))
    .await
    .expect("the next work is answered in time")
    .expect("the folder is selected");

  assert_eq!(next.selected().as_deref(), Some("INBOX"));

  let kept = next.settle(Ok(()));

  kept.expect("the work ends well");
  session
    .folder("INBOX")
    .await
    .expect("the folder is selected again")
    .settle(Ok(()))
    .expect("the work ends well");
  assert_eq!(opened.load(Ordering::SeqCst), 2, "a connection whose work ended well is kept");
}
