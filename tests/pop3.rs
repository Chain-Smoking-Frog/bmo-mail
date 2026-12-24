//! A POP3 account (`docs/mail.md`, 「A POP3 account」): a stand-in POP3 server on this machine holds the maildrop
//! and a stand-in submission server takes what is sent. The account is added through the routes, its inbox listed
//! from the heads the store keeps, a message read whole with its attachment served by its number, new mail told
//! from seen mail by `UIDL` and said once on the event stream, a message another client took off the server
//! forgotten, a reply written, kept in the store and sent, a read receipt sent, the rules and a label carried on
//! the service's own rows, and an account removed with every row the store held for it. A server of RFC 1939
//! alone, answering neither `CAPA` nor `TOP`, is read all the same; nothing is ever deleted from the maildrop.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::Request;
use axum::middleware::{Next, from_fn};
use bmo_mail::account_settings::write_settings;
use bmo_mail::adapters::servers::MailAccount;
use bmo_mail::client::{ClientFailure, MailClient, segment};
use bmo_mail::http::{Standing, router};
use bmo_mail::labels::label_keyword;
use bmo_mail::mail::{MailSettings, RuleAction, RuleCondition, RuleField, RuleMatch};
use bmo_mail::mcp::tools;
use bmo_mail::pop3::session::{greeted, signed_in};
use bmo_mail::pop3::stream::SILENCE;
use bmo_mail::secrets::Secrets;
use bmo_mail::settings::Settings;
use bmo_mail::store::Store;
use bmo_mail::wire::{
  Draft, DraftPatch, EventQuery, Mailbox, Message, MessagePatch, MessageQuery, NewAccount, NewAttachment,
  NewDraft, NewLabel, NewReceipt, NewRule, NewRuleRun, NewSend, NewServer, PartKind, Protocol,
  RuleMatching, Security, Send, SendState,
};
use bmo_mail::wording::Wording;
use bmo_mail::writing::compose::html_to_text;
use bmo_mail::writing::revision::DraftRevision;
use mail_parser::{MessageParser, MimeHeaders};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

use crate::relations::stand_in;
use crate::support::{self, fields, scratch};

const TOKEN: &str = "test-token";
const OWNER: &str = "21";
const PASSWORD: &str = "stand-in";
/// How often the watcher polls in these tests, so a poll's seconds go and what it checks still holds.
const POLL_MS: &str = "20";

const HELLO: &str = "Received: from relay.example.com by mx.example.com; Tue, 27 Oct 2026 12:00:00 +0900\r\n\
                     From: Someone <someone@example.com>\r\nTo: box@example.com\r\nSubject: Hello\r\n\
                     Message-ID: <hello@example.com>\r\nDate: Tue, 27 Oct 2026 11:59:00 +0900\r\n\r\n\
                     hello there\r\n.a line that starts with a dot\r\n";

const ATTACHED: &str = "Received: from relay.example.com by mx.example.com; Wed, 28 Oct 2026 09:00:00 +0900\r\n\
                        From: Other <other@example.com>\r\nTo: box@example.com\r\nSubject: Notes\r\n\
                        Message-ID: <notes@example.com>\r\nDate: Wed, 28 Oct 2026 08:59:00 +0900\r\n\
                        MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"cut\"\r\n\r\n\
                        --cut\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nsee the notes\r\n\
                        --cut\r\nContent-Type: text/plain; name=\"notes.txt\"\r\n\
                        Content-Disposition: attachment; filename=\"notes.txt\"\r\n\
                        Content-Transfer-Encoding: base64\r\n\r\naGVsbG8gZmlsZQ==\r\n--cut--\r\n";

/// The bytes of the picture [`PICTURED`] holds, in base64.
const PICTURE: &str = "cGljdHVyZSBieXRlcw==";

/// A message whose HTML shows two pictures by content id and holds the part of one alone.
const PICTURED: &str = "Received: from relay.example.com by mx.example.com; Fri, 30 Oct 2026 09:00:00 +0900\r\n\
                        From: Someone <someone@example.com>\r\nTo: box@example.com\r\nSubject: Pictured\r\n\
                        Message-ID: <pictured@example.com>\r\nDate: Fri, 30 Oct 2026 08:59:00 +0900\r\n\
                        MIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=\"cut\"\r\n\r\n\
                        --cut\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
                        <p>The chart</p><img src=\"cid:chart@example.com\"><img src=\"cid:lost@example.com\">\r\n\
                        --cut\r\nContent-Type: image/png\r\nContent-ID: <chart@example.com>\r\n\
                        Content-Disposition: inline\r\nContent-Transfer-Encoding: base64\r\n\r\n\
                        cGljdHVyZSBieXRlcw==\r\n--cut--\r\n";

/// A message whose HTML shows one picture `shown` times, by a content id written in another case than the part's.
fn showing_often(shown: usize) -> String {
  PICTURED.replace("<chart@example.com>", "<Chart@Example.com>").replace(
    "<img src=\"cid:chart@example.com\">",
    &"<img src=\"cid:chart@example.com\">".repeat(shown),
  )
}

const FRESH: &str = "Received: from relay.example.com by mx.example.com; Thu, 29 Oct 2026 10:00:00 +0900\r\n\
                     From: Someone <someone@example.com>\r\nTo: box@example.com\r\nSubject: Fresh\r\n\
                     Message-ID: <fresh@example.com>\r\nDate: Thu, 29 Oct 2026 09:59:00 +0900\r\n\r\nnew\r\n";

const ASKING: &str = "Received: from relay.example.com by mx.example.com; Tue, 20 Oct 2026 12:00:00 +0900\r\n\
                      From: Asker <asker@example.com>\r\nTo: box@example.com\r\nSubject: Did it arrive\r\n\
                      Message-ID: <asking@example.com>\r\nDisposition-Notification-To: asker@example.com\r\n\
                      Date: Tue, 20 Oct 2026 11:59:00 +0900\r\n\r\nplease confirm\r\n";

/// What the stand-in POP3 server holds and saw: the maildrop's messages by `UIDL`, whether it speaks RFC 1939
/// alone and refuses `CAPA` and `TOP`, how many sessions signed in, every `RETR` and `DELE` it was sent, and where
/// it breaks off an answer, with how often it has.
#[derive(Default)]
struct Drop {
  messages: Vec<(String, String)>,
  bare: bool,
  sessions: usize,
  retrieved: usize,
  deletes: usize,
  broken: Option<Break>,
  breaks: usize,
}

/// Where the stand-in breaks off: half way through its answer to the command `at`, or its greeting, after which it
/// closes the connection, or holds it open and says no more.
#[derive(Clone, Copy)]
struct Break {
  at: &'static str,
  closes: bool,
}

const GREETING: &str = "GREETING";

/// Writes one answer, broken off where the stand-in is told to; whether the session goes on.
async fn answered<S: AsyncWrite + Unpin>(
  stream: &mut S,
  drop: &Mutex<Drop>,
  to: &str,
  answer: &str,
) -> bool {
  let broken = {
    let mut drop = drop.lock().unwrap();
    let broken = drop.broken.filter(|broken| broken.at == to);

    drop.breaks += usize::from(broken.is_some());
    broken
  };
  let Some(broken) = broken else {
    return write(stream, answer).await;
  };

  write(stream, &answer[..answer.len() / 2]).await;

  if !broken.closes {
    std::future::pending::<()>().await;
  }

  false
}

/// An answer held back: told that the stand-in has read what it answers, and told to answer it.
#[derive(Default)]
struct Pause {
  read: Notify,
  go: Notify,
}

/// What the stand-in submission server took: each message's envelope recipients and its bytes; whether it
/// refuses every message once it has read it; and the pauses it makes before it says what it offers and before it
/// answers a message.
#[derive(Default)]
struct Submitted {
  refusing: bool,
  offering: Option<Arc<Pause>>,
  pause: Option<Arc<Pause>>,
  messages: Vec<(Vec<String>, String)>,
}

fn settings(folder: &Path, account_service: &[(&str, String)]) -> Settings {
  let mut keys = vec![("BMO_MAIL_POP3__POLL_MS", POLL_MS.to_owned())];

  keys.extend(account_service.iter().cloned());
  support::settings(folder, &keys)
}

async fn write<S: AsyncWrite + Unpin>(stream: &mut S, text: &str) -> bool {
  stream.write_all(text.as_bytes()).await.is_ok()
}

/// A multi-line answer: `+OK`, the lines with a leading dot doubled, and the line of one dot.
fn multi_line(body: &str) -> String {
  let mut answer = "+OK\r\n".to_owned();

  for line in body.split_terminator("\r\n") {
    if line.starts_with('.') {
      answer.push('.');
    }

    answer.push_str(line);
    answer.push_str("\r\n");
  }

  answer.push_str(".\r\n");
  answer
}

/// One POP3 session with the stand-in: the maildrop as it stood when it signed in.
async fn serve_pop3<S: AsyncRead + AsyncWrite + Unpin>(stream: S, drop: Arc<Mutex<Drop>>) {
  let mut reader = BufReader::new(stream);
  let mut line = String::new();
  let mut held: Vec<(String, String)> = Vec::new();
  let bare = drop.lock().unwrap().bare;

  if !answered(reader.get_mut(), &drop, GREETING, "+OK stand-in ready\r\n").await {
    return;
  }

  loop {
    line.clear();

    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
      return;
    }

    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |at: usize| words.get(at).and_then(|word| word.parse::<usize>().ok());
    let message =
      |held: &[(String, String)], at: usize| number(at).and_then(|n| held.get(n.wrapping_sub(1))).cloned();
    let command = words.first().map(|word| word.to_ascii_uppercase()).unwrap_or_default();
    let answer = match Some(command.as_str()) {
      Some("CAPA" | "TOP") if bare => "-ERR not known here\r\n".to_owned(),
      Some("CAPA") => "+OK\r\nUSER\r\nUIDL\r\nTOP\r\n.\r\n".to_owned(),
      Some("USER") => "+OK\r\n".to_owned(),
      Some("PASS") if words.get(1) == Some(&PASSWORD) => {
        let mut drop = drop.lock().unwrap();

        drop.sessions += 1;
        held = drop.messages.clone();
        "+OK signed in\r\n".to_owned()
      }
      Some("PASS") => "-ERR not that password\r\n".to_owned(),
      Some("UIDL") => {
        let lines: String = held
          .iter()
          .enumerate()
          .map(|(at, (uidl, _))| format!("{} {uidl}\r\n", at + 1))
          .collect();

        format!("+OK\r\n{lines}.\r\n")
      }
      Some("LIST") => {
        let lines: String = held
          .iter()
          .enumerate()
          .map(|(at, (_, body))| format!("{} {}\r\n", at + 1, body.len()))
          .collect();

        format!("+OK\r\n{lines}.\r\n")
      }
      Some("TOP") => match message(&held, 1) {
        Some((_, body)) => multi_line(&format!("{}\r\n", body.split("\r\n\r\n").next().unwrap_or(""))),
        None => "-ERR no such message\r\n".to_owned(),
      },
      Some("RETR") => {
        drop.lock().unwrap().retrieved += 1;

        match message(&held, 1) {
          Some((_, body)) => multi_line(&body),
          None => "-ERR no such message\r\n".to_owned(),
        }
      }
      Some("DELE") => {
        drop.lock().unwrap().deletes += 1;
        "+OK\r\n".to_owned()
      }
      Some("QUIT") => "+OK bye\r\n".to_owned(),
      _ => "-ERR not known here\r\n".to_owned(),
    };

    if !answered(reader.get_mut(), &drop, &command, &answer).await || command == "QUIT" {
      return;
    }
  }
}

/// One submission conversation with the stand-in: it takes `AUTH PLAIN` and keeps each message it is handed.
async fn serve_smtp(stream: TcpStream, submitted: Arc<Mutex<Submitted>>) {
  let mut reader = BufReader::new(stream);
  let mut line = String::new();
  let mut recipients: Vec<String> = Vec::new();

  if !write(reader.get_mut(), "220 stand-in ready\r\n").await {
    return;
  }

  loop {
    line.clear();

    if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
      return;
    }

    let upper = line.to_ascii_uppercase();
    let answer = if upper.starts_with("EHLO") {
      let offering = submitted.lock().unwrap().offering.clone();

      if let Some(pause) = offering {
        pause.read.notify_one();
        pause.go.notified().await;
      }

      "250-stand-in\r\n250-AUTH PLAIN\r\n250 SIZE 10000000\r\n".to_owned()
    } else if upper.starts_with("AUTH PLAIN") {
      "235 accepted\r\n".to_owned()
    } else if upper.starts_with("MAIL FROM") {
      recipients.clear();
      "250 ok\r\n".to_owned()
    } else if upper.starts_with("RCPT TO") {
      recipients.push(line[8..].trim().trim_start_matches(':').trim().trim_matches(['<', '>']).to_owned());
      "250 ok\r\n".to_owned()
    } else if upper.starts_with("DATA") {
      if !write(reader.get_mut(), "354 go on\r\n").await {
        return;
      }

      let mut data = Vec::new();

      while !data.ends_with(b"\r\n.\r\n") {
        let mut byte = [0u8; 1];

        if reader.read_exact(&mut byte).await.is_err() {
          return;
        }

        data.push(byte[0]);
      }

      let pause = submitted.lock().unwrap().pause.clone();

      if let Some(pause) = pause {
        pause.read.notify_one();
        pause.go.notified().await;
      }

      let mut submitted = submitted.lock().unwrap();

      if submitted.refusing {
        "554 not taken\r\n".to_owned()
      } else {
        submitted
          .messages
          .push((recipients.clone(), String::from_utf8_lossy(&data).into_owned()));
        "250 taken\r\n".to_owned()
      }
    } else if upper.starts_with("QUIT") {
      let _ = write(reader.get_mut(), "221 bye\r\n").await;
      return;
    } else {
      "250 ok\r\n".to_owned()
    };

    if !write(reader.get_mut(), &answer).await {
      return;
    }
  }
}

/// The two stand-ins on ports of their own, served until the test's runtime ends.
async fn stand_ins(drop: Arc<Mutex<Drop>>, submitted: Arc<Mutex<Submitted>>) -> (u16, u16) {
  let pop3 = TcpListener::bind("127.0.0.1:0").await.expect("the POP3 stand-in listens");
  let smtp = TcpListener::bind("127.0.0.1:0").await.expect("the submission stand-in listens");
  let ports = (
    pop3.local_addr().expect("the port is known").port(),
    smtp.local_addr().expect("the port is known").port(),
  );

  tokio::spawn(async move {
    while let Ok((stream, _)) = pop3.accept().await {
      tokio::spawn(serve_pop3(stream, Arc::clone(&drop)));
    }
  });
  tokio::spawn(async move {
    while let Ok((stream, _)) = smtp.accept().await {
      tokio::spawn(serve_smtp(stream, Arc::clone(&submitted)));
    }
  });

  ports
}

/// The service answering on a port of its own, its client acting for the owner, and the stand-ins holding the
/// given maildrop; the account `box` added through the routes, signing in to both stand-ins.
struct Fixture {
  address: String,
  standing: Arc<Standing>,
  client: MailClient,
  drop: Arc<Mutex<Drop>>,
  submitted: Arc<Mutex<Submitted>>,
}

async fn fixture(name: &str, messages: &[(&str, &str)], bare: bool) -> Fixture {
  let folder = scratch("pop3", name);
  let (_relations, account_service) = stand_in().await;
  let settings = settings(&folder, &account_service);
  let store = Store::open(&settings.store.path).await.expect("the store opens");
  let wording = Wording::load(&settings).expect("the words load");
  let standing = Arc::new(Standing::new(settings, store, wording, Some(Secrets::new(&[7; 32]))));
  let app = router(Arc::clone(&standing)).expect("the routes stand");
  let listener = TcpListener::bind("127.0.0.1:0").await.expect("the service listens");
  let address = format!("http://{}", listener.local_addr().expect("the address is known"));

  tokio::spawn(async move { axum::serve(listener, app).await });

  let drop = Arc::new(Mutex::new(Drop {
    messages: messages.iter().map(|(uidl, body)| ((*uidl).to_owned(), (*body).to_owned())).collect(),
    bare,
    ..Drop::default()
  }));
  let submitted = Arc::new(Mutex::new(Submitted::default()));
  let (pop3, smtp) = stand_ins(Arc::clone(&drop), Arc::clone(&submitted)).await;
  let client = MailClient::new(address.clone(), TOKEN).acting_for(OWNER);
  let (pop3, smtp) = (pop3.to_string(), smtp.to_string());

  let own = |protocol: Protocol, port: &str| NewServer {
    link: None,
    protocol,
    name: None,
    host: "127.0.0.1".to_owned(),
    port: Some(port.parse().expect("a port")),
    security: Some(Security::None),
    tls_name: None,
    auth: None,
  };
  let incoming = client
    .create_server(&own(Protocol::Pop3, &pop3))
    .await
    .expect("the POP3 server is kept");
  let outgoing = client
    .create_server(&own(Protocol::Smtp, &smtp))
    .await
    .expect("the submission server is kept");

  client
    .create_account(&NewAccount {
      kind: "pop3-smtp".to_owned(),
      name: "box".to_owned(),
      address: Some("box@example.com".to_owned()),
      incoming_server: Some(incoming.id),
      outgoing_server: Some(outgoing.id),
      settings: None,
      secrets: Some(fields(&[("password", PASSWORD)])),
      authorization: None,
    })
    .await
    .expect("the account signs in to both stand-ins and is kept");

  Fixture {
    address,
    standing,
    client,
    drop,
    submitted,
  }
}

/// Waits for a condition the service reaches in its own time, asking again every few milliseconds; the test
/// fails where it is not reached within the bound.
async fn reached<T, F: Future<Output = Option<T>>>(what: &str, mut ask: impl FnMut() -> F) -> T {
  let waiting = async {
    loop {
      if let Some(found) = ask().await {
        return found;
      }

      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  };

  tokio::time::timeout(Duration::from_secs(20), waiting)
    .await
    .unwrap_or_else(|_| panic!("{what} in time"))
}

/// The send as it ended.
async fn ended(client: &MailClient, send: &Send) -> Send {
  reached("the send ends", || async {
    let now = client.send_of("box", &send.id).await.expect("the send reads");

    (now.state != SendState::Waiting).then_some(now)
  })
  .await
}

/// A call's refusal by a rule of the service: its code, its sentence and the step it names next.
fn ruled_out<T: std::fmt::Debug>(called: Result<T, ClientFailure>) -> (String, String, String) {
  match called {
    Err(ClientFailure::Answered {
      status: 422,
      answer: Some(why),
      ..
    }) => (why.code, why.error, why.next.unwrap_or_default()),
    other => panic!("no refusal by a rule: {other:?}"),
  }
}

/// Whether a call was answered that nothing has the id it names.
fn unknown<T>(called: &Result<T, ClientFailure>) -> bool {
  matches!(called, Err(ClientFailure::Answered { status: 404, answer: Some(why), .. }) if why.code == "not-found")
}

/// A reply to the inbox's one message, as it is started.
async fn started_reply(client: &MailClient) -> Draft {
  let id = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0)
    .id;

  client
    .create_draft(
      "box",
      &NewDraft {
        reply_to: Some(id),
        ..NewDraft::default()
      },
    )
    .await
    .expect("the reply is started")
}

/// Takes the pictures off a draft and writes back the body that shows them, as two clients writing over each
/// other do, and answers the draft read after.
async fn lose_pictures(client: &MailClient, draft: &Draft) -> Draft {
  for body in ["<p>No picture</p>", &draft.body] {
    client
      .change_draft(
        "box",
        &draft.id,
        &DraftPatch {
          body: Some(body.to_owned()),
          ..DraftPatch::default()
        },
      )
      .await
      .expect("the body is written");
  }

  client.draft("box", &draft.id).await.expect("the draft reads")
}

/// A send of a draft `wait_ms` from now, naming no revision and accepting no missing picture.
fn send_in(draft: &Draft, wait_ms: i64) -> NewSend {
  NewSend {
    draft_id: draft.id.clone(),
    send_at: Some(chrono::Utc::now().timestamp_millis() + wait_ms),
    revision: None,
    accept_missing_pictures: Vec::new(),
  }
}

#[tokio::test]
async fn a_pop3_inbox_is_listed_read_and_its_attachment_served_while_mail_never_moves() {
  let fixture = fixture("read", &[("u-hello", HELLO), ("u-notes", ATTACHED)], false).await;
  let client = &fixture.client;
  let kinds = client.account_kinds().await.expect("the kinds read").items;
  let page = client.messages("box", &MessageQuery::default()).await.expect("the inbox lists");
  let subjects: Vec<&str> = page.items.iter().map(|one| one.subject.as_str()).collect();

  assert_eq!(kinds.iter().find(|kind| kind.name == "pop3-smtp").map(|kind| kind.moves), Some(false));
  assert_eq!(subjects, ["Notes", "Hello"], "newest first by the topmost Received line");
  assert!(page.items.iter().all(|one| one.folder_name == "INBOX" && one.text.is_none()));

  let notes = &page.items[0];
  let read = client.message("box", &notes.id).await.expect("the message reads whole");
  let attachment = read.parts.iter().find(|part| part.kind == PartKind::Attachment).expect("an attachment");
  let bytes = client
    .part_content("box", &notes.id, &attachment.part_id)
    .await
    .expect("the attachment serves");

  assert_eq!(read.text.as_deref().map(str::trim), Some("see the notes"));
  assert_eq!(attachment.file_name.as_deref(), Some("notes.txt"));
  assert_eq!(bytes, b"hello file");

  let hello = client.message("box", &page.items[1].id).await.expect("the plain message reads");

  assert!(
    hello
      .text
      .as_deref()
      .is_some_and(|text| text.contains("\n.a line that starts with a dot"))
  );

  let seen = client
    .change_message(
      "box",
      &notes.id,
      &MessagePatch {
        add_flags: vec!["\\Seen".to_owned()],
        ..MessagePatch::default()
      },
    )
    .await
    .expect("the flag is kept")
    .expect("the message stands where it was");
  let moved = client
    .change_message(
      "box",
      &notes.id,
      &MessagePatch {
        folder_name: Some("Drafts".to_owned()),
        ..MessagePatch::default()
      },
    )
    .await;
  let unread = client
    .messages(
      "box",
      &MessageQuery {
        q: Some("is:unread".to_owned()),
        ..MessageQuery::default()
      },
    )
    .await
    .expect("the unread filter lists");
  let listed_again = client.messages("box", &MessageQuery::default()).await.expect("the inbox lists again");

  assert!(seen.flags.contains(&"\\Seen".to_owned()));
  assert!(
    matches!(&moved, Err(ClientFailure::Answered { status: 422, answer: Some(answer), .. }) if answer.code == "not-offered"),
    "{moved:?}"
  );
  assert_eq!(unread.items.iter().map(|one| one.subject.as_str()).collect::<Vec<_>>(), ["Hello"]);
  assert!(
    listed_again.items[0].parts.iter().any(|part| part.kind == PartKind::Attachment),
    "the parts are kept"
  );

  let label = client
    .create_label(
      "box",
      &NewLabel {
        name: "Notes".to_owned(),
        colour: "#3366cc".to_owned(),
      },
    )
    .await
    .expect("the label is made");

  client
    .create_rule(
      "box",
      &NewRule {
        matching: RuleMatching {
          kind: RuleMatch::All,
          conditions: vec![RuleCondition {
            field: RuleField::Subject,
            header: None,
            contains: "notes".to_owned(),
          }],
        },
        actions: vec![RuleAction::Label {
          label_id: label.id.clone(),
        }],
        on: true,
      },
    )
    .await
    .expect("the rule is made");

  let run = client
    .create_rule_run(
      "box",
      &NewRuleRun {
        folder_name: "INBOX".to_owned(),
      },
    )
    .await
    .expect("the rules run over the inbox");
  let labelled = client.message("box", &notes.id).await.expect("the labelled message reads");

  client.delete_label("box", &label.id).await.expect("the label is deleted");

  let unlabelled = client.message("box", &notes.id).await.expect("the message reads again");

  assert_eq!((run.moved_count, run.labelled_count), (0, 1));
  assert_eq!(labelled.label_ids, std::slice::from_ref(&label.id));
  assert!(unlabelled.label_ids.is_empty(), "the label's keyword is taken off with it");

  client.create_draft("box", &NewDraft::default()).await.expect("a draft is kept");
  client.delete_account("box").await.expect("the account is removed");

  let pool = fixture.standing.store.pool();
  let messages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pop3_messages")
    .fetch_one(pool)
    .await
    .expect("the rows count");
  let drafts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM drafts")
    .fetch_one(pool)
    .await
    .expect("the drafts count");

  assert_eq!((messages, drafts), (0, 0), "the account's rows go with it");
  assert_eq!(fixture.drop.lock().unwrap().deletes, 0, "nothing is deleted from the maildrop");
}

#[tokio::test]
async fn a_change_sets_and_takes_off_only_what_it_names_and_one_naming_nothing_is_refused() {
  let fixture = fixture("partial", &[("u-hello", HELLO)], false).await;
  let client = &fixture.client;
  let page = client.messages("box", &MessageQuery::default()).await.expect("the inbox lists");
  let hello = &page.items[0];
  let label = client
    .create_label(
      "box",
      &NewLabel {
        name: "Notes".to_owned(),
        colour: "#3366cc".to_owned(),
      },
    )
    .await
    .expect("the label is made");
  let change = |patch: MessagePatch| async move {
    client
      .change_message("box", &hello.id, &patch)
      .await
      .map(|changed| changed.expect("it stays"))
  };

  change(MessagePatch {
    add_flags: vec!["\\Seen".to_owned(), "\\Flagged".to_owned()],
    add_label_ids: vec![label.id.clone()],
    ..MessagePatch::default()
  })
  .await
  .expect("the flags and the label are set");

  let unstarred = change(MessagePatch {
    remove_flags: vec!["\\Flagged".to_owned()],
    ..MessagePatch::default()
  })
  .await
  .expect("the star is taken off");

  assert_eq!(unstarred.flags, ["\\Seen"], "the flag not named stays");
  assert_eq!(unstarred.label_ids, std::slice::from_ref(&label.id), "the label not named stays");

  let unlabelled = change(MessagePatch {
    remove_label_ids: vec![label.id.clone()],
    ..MessagePatch::default()
  })
  .await
  .expect("the label is taken off");

  assert_eq!((unlabelled.flags, unlabelled.label_ids), (vec!["\\Seen".to_owned()], Vec::new()));

  let refused = |answer: Result<Message, ClientFailure>| match answer {
    Err(ClientFailure::Answered {
      status,
      answer: Some(answer),
      ..
    }) => (status, answer.code, answer.error),
    other => panic!("not refused: {other:?}"),
  };
  let (status, code, error) = refused(change(MessagePatch::default()).await);

  assert_eq!((status, code.as_str()), (400, "bad-request"));
  assert!(error.contains("give addFlags"), "the refusal names the fields to give: {error}");

  let (status, code, _) = refused(
    change(MessagePatch {
      add_flags: vec!["\\Seen".to_owned()],
      remove_flags: vec!["\\Seen".to_owned()],
      ..MessagePatch::default()
    })
    .await,
  );

  assert_eq!((status, code.as_str()), (400, "bad-request"));

  let (status, code, error) = refused(
    change(MessagePatch {
      add_flags: vec![label_keyword(&label.id)],
      ..MessagePatch::default()
    })
    .await,
  );

  assert_eq!((status, code.as_str()), (422, "flag-not-settable"));
  assert!(error.contains("addLabelIds"), "the refusal names where a label goes: {error}");
}

#[tokio::test]
async fn new_mail_is_told_by_uidl_and_said_once_while_mail_already_there_is_not() {
  let fixture = fixture("watch", &[("u-hello", HELLO)], false).await;
  let pool = fixture.standing.store.pool().clone();
  let (stop, stopping) = tokio::sync::watch::channel(false);
  let watching = tokio::spawn(bmo_mail::watcher::watch(Arc::clone(&fixture.standing), stopping));

  // The first poll sets the mark past what the maildrop holds, handling none of it.
  reached("the first poll sets the mark", || {
    let pool = pool.clone();

    async move {
      sqlx::query_scalar::<_, i64>("SELECT last_uid FROM marks WHERE folder = 'INBOX'")
        .fetch_optional(&pool)
        .await
        .expect("the mark reads")
    }
  })
  .await;
  fixture.drop.lock().unwrap().messages.push(("u-fresh".to_owned(), FRESH.to_owned()));

  let query = EventQuery {
    kinds: Some("message.created".to_owned()),
    ..EventQuery::default()
  };
  let created = reached("the new mail is said", || async {
    let page = fixture.client.events(&query).await.expect("the events read");

    (!page.items.is_empty()).then_some(page.items)
  })
  .await;
  // The watcher says an arrival first and lets it go after, so the wait ends only once both are done.
  let owed: i64 = reached("the arrival is let go", || {
    let pool = pool.clone();

    async move {
      let owed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM arrivals")
        .fetch_one(&pool)
        .await
        .expect("the arrivals count");

      (owed == 0).then_some(owed)
    }
  })
  .await;
  let sessions_then = fixture.drop.lock().unwrap().sessions;

  reached("another poll passes", || async {
    (fixture.drop.lock().unwrap().sessions > sessions_then + 1).then_some(())
  })
  .await;

  let said_again = fixture.client.events(&query).await.expect("the events read again").items;

  // Another client takes the first message off the server; the next poll forgets it.
  fixture.drop.lock().unwrap().messages.retain(|(uidl, _)| uidl != "u-hello");

  let kept = reached("the message taken off the server is forgotten", || {
    let pool = pool.clone();

    async move {
      let kept: Vec<String> = sqlx::query_scalar("SELECT uidl FROM pop3_messages")
        .fetch_all(&pool)
        .await
        .expect("the rows read");

      (!kept.iter().any(|uidl| uidl == "u-hello")).then_some(kept)
    }
  })
  .await;

  let _ = stop.send(true);
  let _ = watching.await;

  assert_eq!(created.len(), 1, "only the message new since the mark is new mail: {created:?}");
  assert_eq!(created[0].data["subject"], "Fresh");
  assert_eq!(owed, 0, "the arrival is let go once said");
  assert_eq!(said_again.len(), 1, "a message is said once across polls");
  assert_eq!(kept, ["u-fresh"]);
  assert_eq!(fixture.drop.lock().unwrap().deletes, 0, "nothing is deleted from the maildrop");
}

#[tokio::test]
async fn a_reply_is_kept_as_a_draft_in_the_store_and_sent_over_submission() {
  let fixture = fixture("send", &[("u-hello", HELLO), ("u-asking", ASKING)], false).await;
  let client = &fixture.client;
  let hello = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0);
  let draft = client
    .create_draft(
      "box",
      &NewDraft {
        reply_to: Some(hello.id.clone()),
        ..NewDraft::default()
      },
    )
    .await
    .expect("the reply's draft is kept");
  let changed = client
    .change_draft(
      "box",
      &draft.id,
      &DraftPatch {
        to: Some(vec![Mailbox {
          name: None,
          address: "someone@example.com".to_owned(),
        }]),
        body: Some("<p>thanks</p>".to_owned()),
        ..DraftPatch::default()
      },
    )
    .await
    .expect("the draft is saved again");
  let drafts = client
    .messages(
      "box",
      &MessageQuery {
        folder_name: Some("Drafts".to_owned()),
        ..MessageQuery::default()
      },
    )
    .await
    .expect("the drafts folder lists");

  assert_eq!(changed.id, draft.id, "a draft keeps its id across saves");
  assert_eq!(drafts.items.len(), 1);
  assert_eq!(drafts.items[0].subject, "Re: Hello");

  let send = client
    .create_send(
      "box",
      &NewSend {
        draft_id: draft.id.clone(),
        send_at: Some(chrono::Utc::now().timestamp_millis()),
        revision: None,
        accept_missing_pictures: Vec::new(),
      },
    )
    .await
    .expect("the send is made");
  let ended = ended(client, &send).await;
  let submitted = fixture.submitted.lock().unwrap().messages.clone();
  let gone = client.draft("box", &draft.id).await;
  let original = client.message("box", &hello.id).await.expect("the original reads");

  assert_eq!(ended.state, SendState::Sent, "{:?}", ended.failure);
  assert_eq!(submitted.len(), 1);
  assert_eq!(submitted[0].0, ["someone@example.com"]);
  assert!(submitted[0].1.contains("Subject: Re: Hello"), "{}", submitted[0].1);
  assert!(
    matches!(gone, Err(ClientFailure::Answered { status: 404, .. })),
    "the draft is let go once sent"
  );
  assert!(original.flags.contains(&"\\Answered".to_owned()), "the original is marked answered");

  let asking = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .into_iter()
    .find(|one| one.subject == "Did it arrive")
    .expect("the message asking for a receipt stands");
  let receipt = client
    .create_receipt(
      "box",
      &NewReceipt {
        message_id: asking.id.clone(),
      },
    )
    .await
    .expect("the receipt is sent");
  let answered = client.message("box", &asking.id).await.expect("the asking message reads");
  let submitted = fixture.submitted.lock().unwrap().messages.clone();

  assert!(receipt.sent);
  assert_eq!(submitted.len(), 2);
  assert_eq!(submitted[1].0, ["asker@example.com"]);
  assert!(
    answered.flags.contains(&"$MDNSent".to_owned()),
    "the receipt is marked on the message's row"
  );
}

#[tokio::test]
async fn a_send_naming_a_revision_goes_only_while_the_draft_is_still_that() {
  let fixture = fixture("revision", &[], false).await;
  let client = &fixture.client;
  let draft = client.create_draft("box", &NewDraft::default()).await.expect("a draft is kept");
  let id = draft.id.as_str();
  let write = |patch: DraftPatch| async move {
    client.change_draft("box", id, &patch).await.expect("the draft is saved again")
  };
  let written = write(DraftPatch {
    to: Some(vec![Mailbox {
      name: None,
      address: "someone@example.com".to_owned(),
    }]),
    subject: Some("Plan".to_owned()),
    body: Some("<p>first</p>".to_owned()),
    ..DraftPatch::default()
  })
  .await;
  let attached = client
    .attach(
      "box",
      &written.id,
      &NewAttachment {
        name: "notes.txt".to_owned(),
        media_type: "text/plain".to_owned(),
        content: "aGVsbG8gZmlsZQ==".to_owned(),
        revision: None,
      },
    )
    .await
    .expect("the file is attached");
  let read = || async {
    let read = client.draft("box", &attached.id).await.expect("the draft reads");

    read.revision.expect("a read of a draft answers its revision")
  };
  let send = |revision: String, wait_ms: i64| {
    let new = NewSend {
      draft_id: attached.id.clone(),
      send_at: Some(chrono::Utc::now().timestamp_millis() + wait_ms),
      revision: Some(revision),
      accept_missing_pictures: Vec::new(),
    };

    async move { client.create_send("box", &new).await }
  };
  let subject = |subject: &str| DraftPatch {
    subject: Some(subject.to_owned()),
    ..DraftPatch::default()
  };
  let before = read().await;

  write(subject("Another plan")).await;

  let Err(ClientFailure::Answered {
    status: 422,
    answer: Some(refused),
    ..
  }) = send(before, 0).await
  else {
    panic!("a draft changed after it was read is refused");
  };

  assert_eq!(refused.code, "draft-changed");
  assert!(refused.error.ends_with(": subject"), "{}", refused.error);

  let waiting = send(read().await, 1500).await.expect("the send is made");

  write(DraftPatch {
    body: Some("<p>second</p>".to_owned()),
    ..DraftPatch::default()
  })
  .await;

  let failed = ended(client, &waiting).await;
  let why = failed.failure.unwrap_or_default();

  assert_eq!(failed.state, SendState::Failed);
  assert_eq!(failed.failure_code.as_deref(), Some("draft-changed"));
  assert!(why.ends_with(": body"), "{why}");
  assert!(fixture.submitted.lock().unwrap().messages.is_empty(), "nothing went out");

  // The draft stays, and unchanged since this read it goes.
  let sent = ended(client, &send(read().await, 0).await.expect("the send is made")).await;

  assert_eq!(sent.state, SendState::Sent, "{:?}", sent.failure);
  assert_eq!(sent.failure_code, None);
  assert_eq!(fixture.submitted.lock().unwrap().messages.len(), 1);
}

#[tokio::test]
async fn a_write_naming_a_revision_changes_the_draft_only_while_it_is_still_that() {
  let fixture = fixture("write", &[("u-hello", HELLO)], false).await;
  let client = &fixture.client;
  let id = started_reply(client).await.id;
  let read = || async { client.draft("box", &id).await.expect("the draft reads") };
  let subject = |subject: &str, revision: Option<String>| DraftPatch {
    subject: Some(subject.to_owned()),
    body: Some(format!("<p>{subject}</p>")),
    revision,
    ..DraftPatch::default()
  };
  let file = |name: &str, revision: Option<String>| NewAttachment {
    name: name.to_owned(),
    media_type: "text/plain".to_owned(),
    content: "aGVsbG8gZmlsZQ==".to_owned(),
    revision,
  };
  let opened = read().await.revision;

  // Another client changes the draft and attaches a file to it.
  let elsewhere = client
    .change_draft("box", &id, &subject("Elsewhere", None))
    .await
    .expect("the draft is changed elsewhere");

  assert_eq!(elsewhere.revision, None, "a write that names no revision is answered none");
  client
    .attach("box", &id, &file("plan.txt", None))
    .await
    .expect("a file is attached elsewhere");

  let stands = read().await;

  for refused in [
    client.change_draft("box", &id, &subject("Here", opened.clone())).await,
    client.attach("box", &id, &file("here.txt", opened)).await,
  ] {
    let (code, why, _) = ruled_out(refused);

    assert_eq!(code, "draft-changed");
    assert!(why.ends_with(": subject, body, attachments"), "{why}");
  }

  let after = read().await;
  let files = |draft: &Draft| draft.attachments.iter().map(|one| one.name.clone()).collect::<Vec<_>>();

  assert_eq!((&after.subject, &after.body), (&stands.subject, &stands.body));
  assert_eq!(files(&after), ["plan.txt"]);
  assert_eq!(after.revision, stands.revision, "a refused write changes nothing");

  let changed = client
    .change_draft("box", &id, &subject("Here", after.revision))
    .await
    .expect("the draft as it was read is changed");

  assert!(changed.revision.is_some());
  assert_eq!(changed.revision, read().await.revision);

  let attached = client
    .attach("box", &id, &file("here.txt", changed.revision))
    .await
    .expect("a file is attached to what the change answered");

  assert_eq!(files(&attached), ["plan.txt", "here.txt"]);
  assert_eq!(attached.revision, read().await.revision);

  let send = NewSend {
    revision: attached.revision.clone(),
    ..send_in(&attached, 0)
  };
  let sent = ended(client, &client.create_send("box", &send).await.expect("the send is made")).await;

  assert_eq!(sent.state, SendState::Sent, "{:?}", sent.failure);
}

/// A change of a draft's subject and body to the same text.
fn written(text: &str, revision: Option<String>) -> DraftPatch {
  DraftPatch {
    subject: Some(text.to_owned()),
    body: Some(format!("<p>{text}</p>")),
    revision,
    ..DraftPatch::default()
  }
}

/// How often two calls are made at once, so that one round's lucky order hides nothing.
const ROUNDS: usize = 20;

/// Holds two writes made at once on one revision to one taken, which the draft then is, and one refused.
async fn one_is_taken(client: &MailClient, id: &str, answers: [Result<Draft, ClientFailure>; 2]) {
  let (taken, refused): (Vec<_>, Vec<_>) = answers.into_iter().partition(Result::is_ok);

  assert_eq!((taken.len(), refused.len()), (1, 1), "one write is taken and one refused");

  let taken = taken.into_iter().flatten().next().expect("the write taken");
  let stands = client.draft("box", id).await.expect("the draft reads");

  for refused in refused {
    assert_eq!(ruled_out(refused).0, "draft-changed");
  }

  assert_eq!(json!(stands), json!(taken), "the draft is what the write taken answered");
}

#[tokio::test]
async fn of_two_writes_made_at_once_on_one_revision_one_is_taken_and_the_other_refused() {
  let fixture = fixture("at-once", &[("u-hello", HELLO)], false).await;
  let client = &fixture.client;
  let id = &started_reply(client).await.id;
  let read = || async { client.draft("box", id).await.expect("the draft reads") };
  let change = |text: String, revision: Option<String>| async move {
    client.change_draft("box", id, &written(&text, revision)).await
  };
  let attach = |name: String, revision: Option<String>| async move {
    let file = NewAttachment {
      name,
      media_type: "text/plain".to_owned(),
      content: "aGVsbG8gZmlsZQ==".to_owned(),
      revision,
    };

    client.attach("box", id, &file).await
  };

  for round in 0..ROUNDS {
    let revision = read().await.revision;
    let (one, other) = tokio::join!(
      change(format!("One {round}"), revision.clone()),
      change(format!("Other {round}"), revision),
    );

    one_is_taken(client, id, [one, other]).await;

    let revision = read().await.revision;
    let (attached, changed) = tokio::join!(
      attach(format!("named-{round}.txt"), revision.clone()),
      change(format!("Beside a file {round}"), revision),
    );

    one_is_taken(client, id, [attached, changed]).await;

    // Two that name no revision are both made, the later one on what the earlier one left.
    let (text, name) = (format!("Unnamed {round}"), format!("unnamed-{round}.txt"));
    let (attached, changed) = tokio::join!(attach(name.clone(), None), change(text.clone(), None));

    attached.expect("the file is attached");
    changed.expect("the draft is changed");

    let stands = read().await;

    assert_eq!(stands.subject, text);
    assert!(stands.attachments.iter().any(|file| file.name == name), "{:?}", stands.attachments);
  }
}

#[tokio::test]
async fn a_draft_thrown_away_as_it_is_saved_stays_thrown_away() {
  let fixture = fixture("thrown", &[], false).await;
  let client = &fixture.client;

  for round in 0..ROUNDS {
    let id = client.create_draft("box", &NewDraft::default()).await.expect("a draft is started").id;
    let throw = reqwest::Client::new()
      .delete(format!("{}/accounts/box/drafts/{}", fixture.address, segment(&id)))
      .bearer_auth(TOKEN)
      .header("owner-key", OWNER)
      .send();
    let patch = written(&format!("Saved {round}"), None);
    let (saved, thrown) = tokio::join!(client.change_draft("box", &id, &patch), throw);

    assert_eq!(thrown.expect("the service answers").status(), 204);
    assert!(saved.is_ok() || unknown(&saved), "{saved:?}");
    assert!(unknown(&client.draft("box", &id).await), "round {round}: the draft came back");
  }
}

/// A send of a draft held once the submission server has read its message, and the pause that holds it.
async fn held_send(fixture: &Fixture, draft: &Draft) -> (Send, Arc<Pause>) {
  let pause = Arc::new(Pause::default());

  fixture.submitted.lock().unwrap().pause = Some(Arc::clone(&pause));

  let send = fixture.client.create_send("box", &send_in(draft, 0)).await.expect("the send is made");

  tokio::time::timeout(Duration::from_secs(20), pause.read.notified())
    .await
    .expect("the message is read in time");

  (send, pause)
}

/// A change of a draft, asked for on its own.
fn change_beside(
  client: &MailClient,
  draft: &Draft,
  text: &str,
) -> tokio::task::JoinHandle<Result<Draft, ClientFailure>> {
  let (client, id, patch) = (client.clone(), draft.id.clone(), written(text, None));

  tokio::spawn(async move {
    tokio::time::timeout(Duration::from_secs(20), client.change_draft("box", &id, &patch))
      .await
      .expect("the change is answered in time")
  })
}

#[tokio::test]
async fn a_change_made_while_its_draft_goes_out_is_refused_and_holds_up_no_other_draft() {
  let fixture = fixture("going", &[("u-hello", HELLO)], false).await;
  let client = &fixture.client;
  let reply = started_reply(client).await;
  let other = client
    .create_draft("box", &NewDraft::default())
    .await
    .expect("another draft is started");
  let (send, pause) = held_send(&fixture, &reply).await;
  let late = change_beside(client, &reply, "Late");

  change_beside(client, &other, "Meanwhile")
    .await
    .expect("the change ends")
    .expect("another draft is saved while the first goes out");

  let answered_early = late.is_finished();

  pause.go.notify_one();

  let sent = ended(client, &send).await;
  let late = late.await.expect("the change ends");

  assert_eq!(sent.state, SendState::Sent, "{:?}", sent.failure);
  assert!(unknown(&late), "a change taken as its draft goes out is lost with it: {late:?}");
  assert!(!answered_early, "the change waits for the send");
}

#[tokio::test]
async fn a_send_that_fails_and_a_change_cut_off_leave_the_draft_to_be_written() {
  let fixture = fixture("let-go", &[("u-hello", HELLO)], false).await;
  let client = &fixture.client;
  let reply = started_reply(client).await;

  fixture.submitted.lock().unwrap().refusing = true;

  let (send, pause) = held_send(&fixture, &reply).await;
  let cut = change_beside(client, &reply, "Cut off");
  let waiting = change_beside(client, &reply, "Waited");

  client.draft("box", &reply.id).await.expect("a draft going out still reads");
  cut.abort();
  pause.go.notify_one();

  assert_eq!(ended(client, &send).await.state, SendState::Failed);

  let waited = waiting
    .await
    .expect("the change ends")
    .expect("the change is made on the draft that stays");

  assert_eq!(waited.subject, "Waited");

  let again = change_beside(client, &reply, "Again").await.expect("the change ends");

  assert_eq!(again.expect("the draft is changed again").subject, "Again");
}

/// Tells that what held it is gone.
struct Gone(Arc<Notify>);

impl std::ops::Drop for Gone {
  fn drop(&mut self) {
    self.0.notify_one();
  }
}

#[tokio::test]
async fn a_write_cut_off_while_it_holds_the_drafts_turn_is_finished_before_the_next() {
  let fixture = fixture("cut-holding", &[], false).await;
  let client = &fixture.client;
  let draft = client.create_draft("box", &NewDraft::default()).await.expect("a draft is started");
  let pause = Arc::new(Pause::default());
  let dropped = Arc::new(Notify::new());
  let telling = Arc::clone(&dropped);
  let app = router(Arc::clone(&fixture.standing)).expect("the routes stand").layer(from_fn(
    move |request: Request, next: Next| {
      let gone = Gone(Arc::clone(&telling));

      async move {
        let _gone = gone;

        next.run(request).await
      }
    },
  ));
  let listener = TcpListener::bind("127.0.0.1:0").await.expect("the service listens");
  let cutting =
    MailClient::new(format!("http://{}", listener.local_addr().expect("the address is known")), TOKEN)
      .acting_for(OWNER);

  tokio::spawn(async move { axum::serve(listener, app).await });
  // The file's own size is held against what the submission server takes, asked under the turn.
  fixture.submitted.lock().unwrap().offering = Some(Arc::clone(&pause));

  let id = draft.id.clone();
  let cut = tokio::spawn(async move {
    let file = NewAttachment {
      name: "kept.txt".to_owned(),
      media_type: "text/plain".to_owned(),
      content: "aGVsbG8gZmlsZQ==".to_owned(),
      revision: None,
    };

    cutting.attach("box", &id, &file).await
  });

  tokio::time::timeout(Duration::from_secs(20), pause.read.notified())
    .await
    .expect("the server is asked in time");
  cut.abort();
  tokio::time::timeout(Duration::from_secs(20), dropped.notified())
    .await
    .expect("the request is let go in time");

  let next = change_beside(client, &draft, "Next");

  pause.go.notify_one();

  let next = next.await.expect("the change ends").expect("the next change is made");

  assert_eq!(next.subject, "Next");
  assert_eq!(next.attachments.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), ["kept.txt"]);
}

#[tokio::test]
async fn a_draft_that_lost_pictures_goes_only_where_the_send_accepts_each_by_name() {
  let fixture = fixture("lost", &[("u-pictured", PICTURED)], false).await;
  let client = &fixture.client;
  let lost = lose_pictures(client, &started_reply(client).await).await;
  let names = lost.missing_pictures.clone();
  let send = |revision: Option<String>, accepted: &[String]| {
    let new = NewSend {
      revision,
      accept_missing_pictures: accepted.to_vec(),
      ..send_in(&lost, 0)
    };

    async move { client.create_send("box", &new).await }
  };

  assert_eq!(names.len(), 2, "{names:?}");

  for revision in [None, lost.revision.clone()] {
    let (code, why, next) = ruled_out(send(revision, &[]).await);

    assert_eq!(code, "missing-pictures");
    assert!(why.ends_with(&format!(": {}, {}", names[0], names[1])), "{why}");
    assert!(next.contains("acceptMissingPictures"), "{next}");
  }

  let (code, why, _) = ruled_out(send(None, &names[..1]).await);

  assert_eq!(code, "missing-pictures");
  assert!(why.ends_with(&format!(": {}", names[1])), "only the one not accepted is named: {why}");
  assert!(fixture.submitted.lock().unwrap().messages.is_empty(), "nothing went out");

  let sent = ended(client, &send(lost.revision.clone(), &names).await.expect("the send is made")).await;

  assert_eq!(sent.state, SendState::Sent, "{:?}", sent.failure);
  assert_eq!(fixture.submitted.lock().unwrap().messages.len(), 1);
}

#[tokio::test]
async fn the_plugins_send_goes_without_a_missing_picture_only_where_it_names_it() {
  let fixture = fixture("plugin", &[("u-pictured", PICTURED)], false).await;
  let id = started_reply(&fixture.client).await.id;
  let read = fixture.client.draft("box", &id).await.expect("the draft reads");
  let send = |more: Value| {
    let tool = tools().into_iter().find(|tool| tool.name == "mail_send").expect("the plugin sends");
    let mut asked = json!({ "accountName": "box", "draftId": id, "revision": read.revision });

    asked
      .as_object_mut()
      .expect("an object")
      .extend(more.as_object().expect("an object").clone());

    let client = fixture.client.clone();

    async move { tool.call(client, asked).await }
  };
  let refused = send(json!({})).await.expect_err("a missing picture refuses the send").content();

  assert_eq!(refused["code"], json!("missing-pictures"));
  assert!(
    refused["next"].as_str().is_some_and(|next| next.contains("acceptMissingPictures")),
    "{refused}"
  );

  let sent = send(json!({ "acceptMissingPictures": read.missing_pictures }))
    .await
    .expect("the send is made");

  assert_eq!(sent["state"], json!("waiting"));
}

/// The message [`PICTURED`] with the part of every picture it shows.
fn whole_pictured() -> String {
  PICTURED.replace("<img src=\"cid:lost@example.com\">", "")
}

#[tokio::test]
async fn a_picture_lost_while_a_send_waits_ends_the_send_failed_with_its_code() {
  let fixture = fixture("waiting", &[("u-pictured", &whole_pictured())], false).await;
  let client = &fixture.client;
  let reply = started_reply(client).await;
  let waiting = client.create_send("box", &send_in(&reply, 1500)).await.expect("the send is made");
  let lost = lose_pictures(client, &reply).await;
  let failed = ended(client, &waiting).await;
  let why = failed.failure.unwrap_or_default();

  assert_eq!(failed.state, SendState::Failed);
  assert_eq!(failed.failure_code.as_deref(), Some("missing-pictures"));
  assert!(why.ends_with(&format!(": {}", lost.missing_pictures[0])), "{why}");
  assert!(fixture.submitted.lock().unwrap().messages.is_empty(), "nothing went out");
  assert!(client.draft("box", &reply.id).await.is_ok(), "the draft stays");
}

#[tokio::test]
async fn a_draft_the_server_refused_is_held_to_its_pictures_as_it_is_sent_again() {
  let fixture = fixture("refused", &[("u-pictured", &whole_pictured())], false).await;
  let client = &fixture.client;
  let reply = started_reply(client).await;

  fixture.submitted.lock().unwrap().refusing = true;

  let send = client.create_send("box", &send_in(&reply, 0)).await.expect("the send is made");
  let failed = ended(client, &send).await;

  assert_eq!(failed.state, SendState::Failed);
  assert_eq!(failed.failure_code.as_deref(), Some("upstream-failed"));

  fixture.submitted.lock().unwrap().refusing = false;
  lose_pictures(client, &reply).await;

  assert_eq!(ruled_out(client.create_send("box", &send_in(&reply, 0)).await).0, "missing-pictures");
}

#[tokio::test]
async fn a_draft_whose_send_was_taken_back_is_held_to_its_pictures_as_it_is_sent_again() {
  let fixture = fixture("undone", &[("u-pictured", &whole_pictured())], false).await;
  let client = &fixture.client;
  let reply = started_reply(client).await;
  let waiting = client.create_send("box", &send_in(&reply, 5000)).await.expect("the send is made");

  client.cancel_send("box", &waiting.id).await.expect("the send is taken back");
  lose_pictures(client, &reply).await;

  assert_eq!(ruled_out(client.create_send("box", &send_in(&reply, 0)).await).0, "missing-pictures");
}

#[tokio::test]
async fn a_reply_takes_its_new_text_alone_and_a_draft_with_no_place_for_it_is_refused() {
  let fixture = fixture("lead", &[("u-hello", HELLO)], false).await;
  let client = &fixture.client;
  let account: String = sqlx::query_scalar("SELECT DISTINCT account FROM pop3_messages")
    .fetch_optional(fixture.standing.store.pool())
    .await
    .expect("the rows read")
    .expect("the inbox is kept");

  write_settings(
    fixture.standing.store.pool(),
    &account,
    &MailSettings {
      signature: "<p>The signature</p>".to_owned(),
      receipt_default: false,
      show_images: false,
      undo_send_ms: 0,
    },
  )
  .await
  .expect("the signature is kept");

  let hello = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0);
  let reply = client
    .create_draft(
      "box",
      &NewDraft {
        reply_to: Some(hello.id),
        ..NewDraft::default()
      },
    )
    .await
    .expect("the reply is started");
  let lead = |text: &str| DraftPatch {
    lead: Some(text.to_owned()),
    ..DraftPatch::default()
  };

  client
    .change_draft("box", &reply.id, &lead("<p>First answer</p>"))
    .await
    .expect("the reply takes a lead");
  client
    .change_draft("box", &reply.id, &lead("<p>Second answer</p>"))
    .await
    .expect("the saved reply takes another");

  let body = client.draft("box", &reply.id).await.expect("the reply reads").body;
  let at = |text: &str| body.find(text).unwrap_or_else(|| panic!("no {text} in {body}"));

  assert!(!body.contains("First answer"), "{body}");
  assert!(at("Second answer") < at("The signature"), "{body}");
  assert!(at("The signature") < at("hello there"), "{body}");

  let plain = |text: &str| DraftPatch {
    lead_text: Some(text.to_owned()),
    ..DraftPatch::default()
  };
  let said = "Use <b> here\n  <someone@example.com>";

  client
    .change_draft("box", &reply.id, &plain(said))
    .await
    .expect("the reply takes plain text");

  let body = client.draft("box", &reply.id).await.expect("the reply reads").body;

  assert!(html_to_text(&body).starts_with(said), "{body}");
  assert!(body.contains("The signature") && body.contains("hello there"), "{body}");

  let new = client
    .create_draft("box", &NewDraft::default())
    .await
    .expect("a new message is started");
  let refused = |answer: Result<Draft, ClientFailure>| match answer {
    Err(ClientFailure::Answered {
      status,
      answer: Some(why),
      ..
    }) => (status, why.code),
    other => panic!("no refusal: {other:?}"),
  };

  assert_eq!(
    refused(client.change_draft("box", &new.id, &lead("An answer")).await),
    (422, "no-lead-place".to_owned())
  );
  assert_eq!(
    refused(client.change_draft("box", &new.id, &plain("An answer")).await),
    (422, "no-lead-place".to_owned())
  );

  let whole = Some("<p>A whole body</p>".to_owned());

  for two in [
    DraftPatch {
      body: whole.clone(),
      ..lead("An answer")
    },
    DraftPatch {
      body: whole,
      ..plain("An answer")
    },
    DraftPatch {
      lead: Some("An answer".to_owned()),
      ..plain("An answer")
    },
  ] {
    assert_eq!(
      refused(client.change_draft("box", &reply.id, &two).await),
      (400, "bad-request".to_owned())
    );
  }

  assert_eq!(
    client.draft("box", &reply.id).await.expect("the reply reads").body,
    body,
    "a refused change leaves the draft as it stood"
  );
}

#[tokio::test]
async fn a_reply_is_sent_with_the_pictures_its_quote_shows_and_only_as_it_was_read() {
  let fixture = fixture("pictures", &[("u-pictured", PICTURED)], false).await;
  let client = &fixture.client;
  let pictured = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0);
  let reply = client
    .create_draft(
      "box",
      &NewDraft {
        reply_to: Some(pictured.id),
        ..NewDraft::default()
      },
    )
    .await
    .expect("the reply is started");

  let id = reply.id.as_str();
  let read = || async {
    let read = client.draft("box", id).await.expect("the reply reads");
    let revision = read.revision.expect("a read of a draft answers its revision");

    (read.body, revision.parse::<DraftRevision>().expect("a revision reads"))
  };
  let write = |patch: DraftPatch| async move {
    client.change_draft("box", id, &patch).await.expect("the reply is saved again");
  };
  let lead = |text: &str| DraftPatch {
    lead: Some(text.to_owned()),
    ..DraftPatch::default()
  };
  let whole = |body: String| DraftPatch {
    body: Some(body),
    ..DraftPatch::default()
  };
  let (_, started) = read().await;

  write(lead("An answer")).await;

  let (body, answered) = read().await;

  assert_eq!(started.changed(&answered), ["body"], "the new text is part of what was read");

  // The service writes the same reply anew, its quote and its picture built again.
  write(lead("An answer")).await;
  assert_eq!(read().await.1, answered, "a reply saved as it stood is still what was read");

  let named = body
    .split("src=\"")
    .nth(1)
    .and_then(|rest| rest.split('"').next())
    .expect("the quote shows a picture");

  for (held, other) in [("The chart", "The table"), (named, "data:image/png;base64,b3RoZXIgYnl0ZXM=")] {
    write(whole(body.replace(held, other))).await;
    assert_eq!(
      answered.changed(&read().await.1),
      ["body"],
      "the quote's {held} is part of what was read"
    );
  }

  // Every other picture gone from the draft, the one it was read with is written back with its bytes.
  write(whole(body.replace(named, &format!("data:image/png;base64,{PICTURE}")))).await;
  client
    .create_send(
      "box",
      &NewSend {
        draft_id: reply.id.clone(),
        send_at: Some(chrono::Utc::now().timestamp_millis()),
        revision: Some(answered.to_string()),
        accept_missing_pictures: reply.missing_pictures.clone(),
      },
    )
    .await
    .expect("the send is made");

  let sent = reached("the reply goes out", || async {
    fixture.submitted.lock().unwrap().messages.first().map(|(_, sent)| sent.clone())
  })
  .await;
  let sent = MessageParser::default().parse(sent.as_bytes()).expect("the sent message reads");
  let html = sent.body_html(0).expect("the reply has an HTML body");
  let shown: Vec<&str> =
    html.split("src=\"cid:").skip(1).filter_map(|rest| rest.split('"').next()).collect();
  let held = |cid: &str| sent.parts.iter().find(|part| part.content_id() == Some(cid));

  assert!(html.contains("An answer") && html.contains("The chart"), "{html}");
  assert_eq!(shown.len(), 2, "{html}");
  assert_eq!(held(shown[0]).expect("the picture's part").contents(), b"picture bytes");
  assert_eq!(shown[1], "lost@example.com", "a picture the original never held is left as it stood");
}

#[tokio::test]
async fn a_reply_carries_a_picture_its_quote_names_percent_encoded() {
  let encoded = PICTURED.replace("cid:chart@example.com", "cid:chart%40example.com");
  let fixture = fixture("percent", &[("u-pictured", &encoded)], false).await;
  let reply = started_reply(&fixture.client).await;
  let read = fixture.client.draft("box", &reply.id).await.expect("the reply reads");

  for answered in [&reply, &read] {
    let named = answered
      .pictures
      .first()
      .and_then(|one| one.content_id.clone())
      .expect("the quote's picture");

    assert_eq!(answered.pictures.len(), 1);
    assert!(answered.body.contains(&format!("src=\"cid:{named}\"")), "{}", answered.body);
    assert_eq!(answered.missing_pictures, ["lost@example.com"]);
  }
}

#[tokio::test]
async fn a_reply_carries_a_picture_its_quote_shows_many_times_once() {
  let often = showing_often(50);
  let fixture = fixture("often", &[("u-often", &often)], false).await;
  let client = &fixture.client;
  let id = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0)
    .id;
  let reply = client
    .create_draft(
      "box",
      &NewDraft {
        reply_to: Some(id),
        ..NewDraft::default()
      },
    )
    .await
    .expect("the reply is started");
  let read = client.draft("box", &reply.id).await.expect("the reply reads");
  let listed: Vec<_> = read
    .pictures
    .iter()
    .map(|one| (one.name.as_str(), one.media_type.as_str(), one.size))
    .collect();

  assert_eq!(listed, [("image1.png", "image/png", 13)]);
  assert!(!read.body.contains("data:"), "{}", read.body);
  assert_eq!(read.body.matches("src=\"cid:").count(), 51, "{}", read.body);

  // The body as it was read, written back, keeps the pictures it names.
  client
    .change_draft(
      "box",
      &reply.id,
      &DraftPatch {
        body: Some(read.body.clone()),
        ..DraftPatch::default()
      },
    )
    .await
    .expect("the body is written back");

  let again = client.draft("box", &reply.id).await.expect("the reply reads again");

  assert_eq!((again.body, &again.revision), (read.body, &read.revision));

  client
    .create_send(
      "box",
      &NewSend {
        draft_id: reply.id.clone(),
        send_at: Some(chrono::Utc::now().timestamp_millis()),
        revision: read.revision,
        accept_missing_pictures: read.missing_pictures,
      },
    )
    .await
    .expect("the send is made");

  let sent = reached("the reply goes out", || async {
    fixture.submitted.lock().unwrap().messages.first().map(|(_, sent)| sent.clone())
  })
  .await;
  let sent = MessageParser::default().parse(sent.as_bytes()).expect("the sent message reads");
  let pictures: Vec<&[u8]> = sent
    .parts
    .iter()
    .filter(|part| part.content_type().is_some_and(|kind| kind.ctype() == "image"))
    .map(|part| part.contents())
    .collect();

  assert_eq!(pictures, [b"picture bytes"]);
}

#[tokio::test]
async fn every_answer_of_a_draft_names_the_pictures_its_body_shows_and_the_draft_does_not_hold() {
  let fixture = fixture("missing", &[("u-pictured", PICTURED)], false).await;
  let client = &fixture.client;
  let id = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0)
    .id;
  let reply = client
    .create_draft(
      "box",
      &NewDraft {
        reply_to: Some(id),
        ..NewDraft::default()
      },
    )
    .await
    .expect("the reply is started");
  let other = client
    .create_draft("box", &NewDraft::default())
    .await
    .expect("another draft is started");
  let write = |id: String, body: String| async move {
    let patch = DraftPatch {
      body: Some(body),
      ..DraftPatch::default()
    };

    client
      .change_draft("box", &id, &patch)
      .await
      .expect("a body naming a picture the draft lacks is saved")
  };
  let gone = reply.pictures[0].content_id.clone().expect("the quote's picture has an id");
  let both = [gone, "lost@example.com".to_owned()];

  assert_eq!(reply.missing_pictures, both[1..], "a picture the original never held");
  assert!(other.missing_pictures.is_empty());

  let emptied = write(reply.id.clone(), "<p>No picture</p>".to_owned()).await;

  assert!(emptied.pictures.is_empty() && emptied.missing_pictures.is_empty());

  // The body as it was first read, shown twice over, names a picture that has left the draft.
  assert_eq!(write(reply.id.clone(), reply.body.repeat(2)).await.missing_pictures, both);
  assert_eq!(client.draft("box", &reply.id).await.expect("the reply reads").missing_pictures, both);
  assert_eq!(write(other.id, reply.body).await.missing_pictures, both, "another draft's body");
}

#[tokio::test]
async fn a_reply_reads_its_original_and_every_picture_it_shows_from_one_fetch() {
  let both = PICTURED.replace(
    "\r\n--cut--\r\n",

      "\r\n--cut\r\nContent-Type: image/png\r\nContent-ID: <lost@example.com>\r\n\
       Content-Disposition: inline\r\nContent-Transfer-Encoding: base64\r\n\r\nb3RoZXIgYnl0ZXM=\r\n--cut--\r\n",
  );
  let fixture = fixture("fetch", &[("u-both", &both)], false).await;
  let client = &fixture.client;
  let id = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0)
    .id;
  let before = fixture.drop.lock().unwrap().retrieved;
  let reply = client
    .create_draft(
      "box",
      &NewDraft {
        reply_to: Some(id),
        ..NewDraft::default()
      },
    )
    .await
    .expect("the reply is started");
  let carried: Vec<u64> = reply.pictures.iter().map(|one| one.size).collect();

  assert_eq!(carried, [13, 11]);
  assert_eq!(fixture.drop.lock().unwrap().retrieved, before + 1);
}

#[tokio::test]
async fn a_picture_a_forward_hides_is_listed_and_goes_out() {
  let hiding = PICTURED.replace(
    "<img src=\"cid:chart@example.com\">",
    "<div style=\"display:none\"><img src=\"cid:chart@example.com\"></div>",
  );
  let fixture = fixture("hidden", &[("u-hiding", &hiding)], false).await;
  let client = &fixture.client;
  let id = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0)
    .id;
  let forward = client
    .create_draft(
      "box",
      &NewDraft {
        forward: Some(id),
        ..NewDraft::default()
      },
    )
    .await
    .expect("the forward is started");

  client
    .change_draft(
      "box",
      &forward.id,
      &DraftPatch {
        to: Some(vec![Mailbox {
          name: None,
          address: "someone@example.com".to_owned(),
        }]),
        ..DraftPatch::default()
      },
    )
    .await
    .expect("the forward is addressed");

  let read = client.draft("box", &forward.id).await.expect("the forward reads");

  client
    .create_send(
      "box",
      &NewSend {
        draft_id: forward.id.clone(),
        send_at: Some(chrono::Utc::now().timestamp_millis()),
        revision: read.revision,
        accept_missing_pictures: read.missing_pictures,
      },
    )
    .await
    .expect("the send is made");

  let sent = reached("the forward goes out", || async {
    fixture.submitted.lock().unwrap().messages.first().map(|(_, sent)| sent.clone())
  })
  .await;
  let sent = MessageParser::default().parse(sent.as_bytes()).expect("the sent message reads");
  let gone: Vec<(Option<&str>, u64)> = sent
    .parts
    .iter()
    .filter(|part| part.content_type().is_some_and(|kind| kind.ctype() == "image"))
    .map(|part| (part.content_id(), part.contents().len() as u64))
    .collect();
  let listed: Vec<(Option<&str>, u64)> =
    read.pictures.iter().map(|one| (one.content_id.as_deref(), one.size)).collect();

  assert_eq!(gone.len(), 1);
  assert_eq!(listed, gone, "every picture that went out was listed before");
}

#[tokio::test]
async fn a_drafts_answers_hold_the_bytes_of_its_pictures_only_where_a_read_asks_for_them() {
  let fixture = fixture("bytes", &[("u-pictured", PICTURED)], false).await;
  let pictured = fixture
    .client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists")
    .items
    .remove(0);
  let call = |name: &'static str, asked: Value| {
    let tool = tools().into_iter().find(|tool| tool.name == name).expect("the plugin lists the tool");
    let client = fixture.client.clone();

    async move { tool.call(client, asked).await.expect("the tool answers") }
  };
  let started = call("mail_draft", json!({ "accountName": "box", "replyTo": pictured.id })).await;
  let id = started["id"].as_str().expect("the draft has an id").to_owned();
  let changed =
    call("mail_draft_update", json!({ "accountName": "box", "draftId": id, "lead": "An answer" })).await;
  let read = call("mail_draft_read", json!({ "accountName": "box", "draftId": id })).await;

  for answer in [&started, &changed, &read] {
    let text = answer.to_string();

    assert!(!text.contains("data:") && !text.contains(PICTURE), "{text}");
    assert_eq!(answer["pictures"][0]["size"], json!(13), "{text}");
    assert_eq!(answer["pictures"][0]["content"], Value::Null, "{text}");
  }

  let asked: Value = reqwest::Client::new()
    .get(format!("{}/accounts/box/drafts/{}?pictureData=true", fixture.address, segment(&id)))
    .bearer_auth(TOKEN)
    .header("owner-key", OWNER)
    .send()
    .await
    .expect("the service answers")
    .json()
    .await
    .expect("the draft reads");

  assert_eq!(asked["pictures"][0]["content"], json!(PICTURE), "{asked}");
  assert_eq!(asked["body"], read["body"], "the body names its pictures either way");
}

#[tokio::test]
async fn a_server_of_rfc_1939_alone_answering_neither_capa_nor_top_is_read_all_the_same() {
  let fixture = fixture("bare", &[("u-hello", HELLO), ("u-notes", ATTACHED)], true).await;
  let client = &fixture.client;
  let page = client
    .messages("box", &MessageQuery::default())
    .await
    .expect("the inbox lists from heads read whole");
  let subjects: Vec<&str> = page.items.iter().map(|one| one.subject.as_str()).collect();
  let notes = client.message("box", &page.items[0].id).await.expect("the message reads whole");

  assert_eq!(subjects, ["Notes", "Hello"]);
  assert_eq!(notes.text.as_deref().map(str::trim), Some("see the notes"));
  assert_eq!(fixture.drop.lock().unwrap().deletes, 0, "nothing is deleted from the maildrop");
}

/// A session over an in-memory connection whose stand-in breaks off as told, and keeps the connection open.
async fn over_duplex(broken: Option<Break>, body: &str) -> Result<Option<Vec<u8>>, String> {
  let (near, far) = tokio::io::duplex(1024);
  let drop = Arc::new(Mutex::new(Drop {
    messages: vec![("u-one".to_owned(), body.to_owned())],
    broken,
    ..Drop::default()
  }));
  let account = MailAccount {
    address: "box@example.com".to_owned(),
    login: "box".to_owned(),
    password: PASSWORD.to_owned(),
  };

  tokio::spawn(serve_pop3(far, drop));

  let client = greeted(Box::new(near)).await.map_err(|why| why.to_string())?;
  let mut session = signed_in(client, &account).await.map_err(|why| why.to_string())?;
  let read = match broken {
    Some(Break { at: "UIDL", .. }) => session.listing().await.map(|_| None),
    Some(Break { at: "TOP", .. }) => session.head(1).await,
    _ => session.message(1).await,
  };

  session.quit().await;
  read.map_err(|why| why.to_string())
}

#[tokio::test(start_paused = true)]
async fn a_pop3_server_that_falls_silent_is_waited_for_only_once() {
  for at in [GREETING, "PASS", "UIDL", "TOP", "RETR", "QUIT"] {
    let started = tokio::time::Instant::now();
    let broken = Some(Break { at, closes: false });
    let read = tokio::time::timeout(SILENCE * 10, over_duplex(broken, HELLO))
      .await
      .unwrap_or_else(|_| panic!("{at}: the session ends"));
    let waited = started.elapsed();

    assert_eq!(read.is_ok(), at == "QUIT", "{at}: {read:?}");
    assert!(waited >= SILENCE && waited < SILENCE * 2, "{at}: waited {waited:?}");
  }
}

#[tokio::test(start_paused = true)]
async fn a_message_coming_in_slowly_is_read_whole_however_long_it_takes() {
  let (near, mut far) = tokio::io::duplex(1024);
  let pieces = ["+OK\r\n", "Subject: slow\r\n", "\r\n", "one\r\n", "two\r\n", ".\r\n"];
  let account = MailAccount {
    address: "box@example.com".to_owned(),
    login: "box".to_owned(),
    password: PASSWORD.to_owned(),
  };

  tokio::spawn(async move {
    let mut reader = BufReader::new(&mut far);
    let mut line = String::new();

    write(reader.get_mut(), "+OK ready\r\n").await;

    while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
      if line.starts_with("RETR") {
        for piece in pieces {
          tokio::time::sleep(SILENCE - Duration::from_secs(1)).await;
          write(reader.get_mut(), piece).await;
        }
      } else if line.starts_with("CAPA") {
        write(reader.get_mut(), "+OK\r\n.\r\n").await;
      } else {
        write(reader.get_mut(), "+OK\r\n").await;
      }

      line.clear();
    }
  });

  let read = tokio::time::timeout(SILENCE * 10, async {
    let client = greeted(Box::new(near)).await.expect("the greeting reads");
    let mut session = signed_in(client, &account).await.expect("it signs in");

    session.message(1).await.expect("the slow message reads")
  })
  .await
  .expect("the session ends");

  assert_eq!(read.as_deref(), Some(b"Subject: slow\r\n\r\none\r\ntwo".as_slice()));
}

/// Runs a scenario on a thread and runtime of its own and fails where it has not ended in time: a read that never
/// yields stops every timer of its runtime, and the runtime's end with it.
fn ends_in_time(scenario: impl Future<Output = ()> + std::marker::Send + 'static) {
  let (done, ended) = std::sync::mpsc::channel();
  let running = std::thread::spawn(move || {
    tokio::runtime::Runtime::new().expect("a runtime").block_on(scenario);

    let _ = done.send(());
  });

  if ended.recv_timeout(Duration::from_secs(45)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
    panic!("the service ends what a closed connection cut short");
  }

  if let Err(why) = running.join() {
    std::panic::resume_unwind(why);
  }
}

fn closing_at(fixture: &Fixture, at: Option<&'static str>) {
  let mut drop = fixture.drop.lock().unwrap();

  drop.broken = at.map(|at| Break { at, closes: true });
  drop.breaks = 0;
}

#[test]
fn a_pop3_connection_closed_half_way_fails_that_request_and_the_next_one_reads() {
  ends_in_time(async {
    for at in [GREETING, "PASS", "UIDL", "RETR", "QUIT"] {
      let fixture = fixture(&format!("closed-{at}"), &[("u-hello", HELLO)], false).await;
      let client = &fixture.client;
      let id = client.messages("box", &MessageQuery::default()).await.expect("the inbox lists").items[0]
        .id
        .clone();

      closing_at(&fixture, Some(at));

      let cut = client.message("box", &id).await;

      assert!(fixture.drop.lock().unwrap().breaks > 0, "{at}: the connection was closed there");

      if at == "QUIT" {
        assert!(cut.is_ok(), "{at}: what was read stands: {cut:?}");
      } else {
        assert!(
          matches!(&cut, Err(ClientFailure::Answered { status: 502, answer: Some(answer), .. }) if answer.code == "upstream-failed"),
          "{at}: {cut:?}"
        );
      }

      closing_at(&fixture, None);
      client
        .message("box", &id)
        .await
        .unwrap_or_else(|why| panic!("{at}: the next read answers: {why:?}"));
    }
  });
}

#[test]
fn new_mail_is_still_told_after_a_poll_whose_connection_closed_half_way() {
  ends_in_time(async {
    let fixture = fixture("closed-watch", &[("u-hello", HELLO)], false).await;
    let pool = fixture.standing.store.pool().clone();
    let (stop, stopping) = tokio::sync::watch::channel(false);
    let watching = tokio::spawn(bmo_mail::watcher::watch(Arc::clone(&fixture.standing), stopping));

    reached("the first poll sets the mark", || async {
      sqlx::query_scalar::<_, i64>("SELECT last_uid FROM marks WHERE folder = 'INBOX'")
        .fetch_optional(&pool)
        .await
        .expect("the mark reads")
    })
    .await;
    closing_at(&fixture, Some("RETR"));
    fixture.drop.lock().unwrap().messages.push(("u-fresh".to_owned(), FRESH.to_owned()));
    reached("a poll is cut short", || async {
      (fixture.drop.lock().unwrap().breaks > 0).then_some(())
    })
    .await;
    closing_at(&fixture, None);

    let query = EventQuery {
      kinds: Some("message.created".to_owned()),
      ..EventQuery::default()
    };
    let created = reached("the new mail is said", || async {
      let page = fixture.client.events(&query).await.expect("the events read");

      (!page.items.is_empty()).then_some(page.items)
    })
    .await;

    let _ = stop.send(true);
    let _ = watching.await;

    assert_eq!(created.len(), 1, "{created:?}");
    assert_eq!(created[0].data["subject"], "Fresh");
  });
}
