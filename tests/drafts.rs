//! A draft that names no sender stays without one: it is read back with none, and refused where a message ID,
//! a read receipt or a send needs the From header (`docs/api.md`, 「Drafts」). The new text of a reply is replaced
//! alone, whatever the text and the original hold (`docs/api.md`, 「Writing」).

use std::path::Path;

use bmo_mail::adapters::Pending;
use bmo_mail::fault::MailFault;
use bmo_mail::mail::{
  Draft, DraftKind, MailAddress, MailListMessage, MailMessage, MailRef, MailSettings, OpenedPart,
};
use bmo_mail::settings::Settings;
use bmo_mail::wording::Wording;
use bmo_mail::writing::compose::{
  Purpose, ResolvedAttachment, build_message, new_draft, reply_draft, with_lead,
};
use bmo_mail::writing::drafts::{PartSource, draft_of, member};
use bmo_mail::writing::revision::DraftRevision;
use bmo_mail::writing::submission::outgoing;

use crate::support::{self, scratch};

struct NoParts;

impl PartSource for NoParts {
  fn open_part<'a>(&'a self, _at: &'a MailRef, _part: &'a str) -> Pending<'a, Option<OpenedPart>> {
    Box::pin(async { Ok(None) })
  }
}

fn settings() -> MailSettings {
  MailSettings {
    signature: String::new(),
    receipt_default: false,
    show_images: false,
    undo_send_ms: 0,
  }
}

/// A draft to `tester@example.com` that names no sender.
fn unsigned() -> Draft {
  let mut draft = new_draft("tester@example.com", &settings());

  draft.from = None;
  draft.to = vec![MailAddress {
    name: String::new(),
    address: "tester@example.com".to_owned(),
  }];

  draft
}

fn refusal(fault: MailFault) -> (String, String) {
  match fault {
    MailFault::Refused(asked) => (asked.code.into_owned(), asked.error),
    MailFault::Server(why) => panic!("a server fault, not a refusal: {why}"),
  }
}

fn read_back(source: &[u8]) -> MailMessage {
  MailMessage {
    listed: MailListMessage {
      folder: "Drafts".to_owned(),
      uid: 1,
      key: String::new(),
      message_id: None,
      subject: String::new(),
      from: Vec::new(),
      to: Vec::new(),
      date: 0,
      seen: true,
      flagged: false,
      answered: false,
      draft: true,
      receipt_answered: false,
      flags: Vec::new(),
      labels: Vec::new(),
      has_attachments: false,
      snippet: String::new(),
    },
    cc: Vec::new(),
    bcc: Vec::new(),
    reply_to: Vec::new(),
    in_reply_to: None,
    references: Vec::new(),
    receipt_to: None,
    text: Some(String::from_utf8_lossy(source).into_owned()),
    html: None,
    attachments: Vec::new(),
    inline: Vec::new(),
    text_part: None,
    html_part: None,
  }
}

#[test]
fn a_draft_with_no_sender_is_saved_and_read_back_with_none() {
  let draft = unsigned();
  let raw = build_message(&draft, &[], Purpose::Draft, draft.message_id.as_deref(), 0)
    .expect("a draft with its own message id is built");

  assert!(!String::from_utf8_lossy(&raw).to_lowercase().contains("\r\nfrom:"));

  let at = MailRef {
    folder: "Drafts".to_owned(),
    uid: 1,
  };
  let read = draft_of(&raw, &read_back(&raw), &at).expect("the draft reads back");

  assert_eq!(read.from, None);
  assert_eq!(member("tester", &read).from, None);
}

#[tokio::test]
async fn a_message_id_a_receipt_and_a_send_each_need_the_from_header() {
  let mut draft = unsigned();

  draft.message_id = None;

  let (code, why) = refusal(build_message(&draft, &[], Purpose::Draft, None, 0).unwrap_err());

  assert_eq!(code, "no-from");
  assert!(why.contains("From header"), "{why}");

  draft.message_id = Some("<one@example.com>".to_owned());
  draft.receipt = true;
  assert_eq!(
    refusal(build_message(&draft, &[], Purpose::Draft, draft.message_id.as_deref(), 0).unwrap_err()).0,
    "no-from"
  );

  draft.receipt = false;

  let (code, why) = refusal(
    outgoing(&NoParts, Path::new("."), None, &draft, None)
      .await
      .err()
      .expect("a draft with no sender is not sent"),
  );

  assert_eq!(code, "no-from");
  assert!(why.contains("From header"), "{why}");
}

#[test]
fn a_draft_started_in_an_account_names_it_as_its_sender() {
  let draft = new_draft("tester@example.com", &settings());

  assert_eq!(draft.from.as_deref(), Some("tester@example.com"));
  assert_eq!(draft.kind, DraftKind::New);
  assert_eq!(
    member("tester", &draft).from.map(|from| from.address),
    Some("tester@example.com".to_owned())
  );
}

fn file(content: &[u8]) -> ResolvedAttachment {
  ResolvedAttachment {
    filename: "notes.txt".to_owned(),
    kind: "text/plain".to_owned(),
    content: content.to_vec(),
  }
}

#[test]
fn a_revision_names_the_part_that_changed_and_only_it() {
  let draft = unsigned();
  let read = DraftRevision::of(&draft, &[file(b"one")]);
  let changed = |edit: fn(&mut Draft), attached: &[u8]| {
    let mut now = draft.clone();

    edit(&mut now);
    read.changed(&DraftRevision::of(&now, &[file(attached)]))
  };

  assert!(changed(|_| {}, b"one").is_empty());
  assert_eq!(changed(|now| now.bcc = std::mem::take(&mut now.to), b"one"), ["recipients"]);
  assert_eq!(changed(|now| now.subject.push('!'), b"one"), ["subject"]);
  assert_eq!(changed(|now| now.html.push('!'), b"one"), ["body"]);
  assert_eq!(changed(|_| {}, b"two"), ["attachments"]);
  assert_eq!(read.to_string().parse::<DraftRevision>().expect("a written revision reads"), read);
}

/// A signed reply to a message whose HTML body is `quoted`, as it is started.
fn signed_reply(name: &str, quoted: &str) -> String {
  let settings_file: Settings = support::settings(&scratch("drafts", name), &[]);
  let wording = Wording::load(&settings_file).expect("the words load");
  let mut original = read_back(b"");

  original.html = Some(quoted.to_owned());

  let signed = MailSettings {
    signature: "<p>The signature</p>".to_owned(),
    ..settings()
  };

  reply_draft(&original, "tester@example.com", false, &signed, &wording).html
}

#[test]
fn a_lead_replaces_the_new_text_alone_even_where_it_closes_more_than_it_opened() {
  let started = signed_reply("lead", "<div>The question</div>");
  let (_, below) = started.split_once("<p></p></div>").expect("the reply opens with an empty place");
  let first =
    with_lead(&started, "<p>First answer</p></div><p>and more</p>").expect("the reply has a place");
  let second = with_lead(&first, "Second\nanswer").expect("the place still stands");

  assert!(below.contains("The signature") && below.contains("<div>The question</div>"), "{below}");
  assert_eq!(first, format!("<div data-lead><p>First answer</p><p>and more</p></div>{below}"));
  assert_eq!(second, format!("<div data-lead><p>Second<br>answer</p></div>{below}"));
}

#[test]
fn a_place_in_the_original_is_never_taken_for_the_drafts_own() {
  let started = signed_reply("quoted", "<div data-lead=\"\"><p>The question</p></div>");
  let (_, below) = started.split_once("<p></p></div>").expect("the reply opens with an empty place");

  assert!(below.contains("The question"), "{below}");
  assert_eq!(with_lead(below, "An answer"), None, "the reply's own place is gone");
}
