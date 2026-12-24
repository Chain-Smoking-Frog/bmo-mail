//! A draft that names no sender stays without one: it is read back with none, and refused where a message ID,
//! a read receipt or a send needs the From header (`docs/api.md`, 「Drafts」). The new text of a reply is replaced
//! alone, whatever the text and the original hold (`docs/api.md`, 「Writing」).

use std::path::Path;

use bmo_mail::adapters::Pending;
use bmo_mail::fault::MailFault;
use bmo_mail::mail::{
  Draft, DraftKind, MailAddress, MailListMessage, MailMessage, MailRef, MailSettings, OpenedPart, Picture,
};
use bmo_mail::settings::Settings;
use bmo_mail::wording::Wording;
use bmo_mail::writing::agreed::Agreed;
use bmo_mail::writing::compose::{
  Purpose, Quoted, ResolvedAttachment, build_message, forward_draft, html_to_text, new_draft, reply_draft,
};
use bmo_mail::writing::drafts::{PartSource, draft_of, member};
use bmo_mail::writing::lead::with_lead;
use bmo_mail::writing::revision::DraftRevision;
use bmo_mail::writing::submission::outgoing;
use mail_parser::{MessageParser, MimeHeaders};
use scraper::{ElementRef, Html, Selector};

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
    outgoing(&NoParts, Path::new("."), None, &draft, &Agreed::default())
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

fn picture(cid: &str, content: &[u8]) -> Picture {
  Picture {
    cid: cid.to_owned(),
    kind: "image/png".to_owned(),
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
  assert_eq!(changed(|now| now.pictures.push(picture("one", b"bytes")), b"one"), ["body"]);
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

  reply_draft(&Quoted::of(original, &[], 0), "tester@example.com", false, &signed, &wording).html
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
fn an_address_in_angle_brackets_stays_in_a_lead() {
  let started = signed_reply("address", "<p>The question</p>");
  let said = "Write to Someone <Someone@Example.com> or <https://example.com/a?b=c>\nThanks";

  for lead in [said.to_owned(), format!("<p>{said}</p>")] {
    let written = with_lead(&started, &lead).expect("the reply has a place");
    let read = html_to_text(&written);

    assert!(read.contains("Someone <Someone@Example.com> or <https://example.com/a?b=c>"), "{read}");
  }

  for link in ["<https://example.com/?a=1&section=2>", "<https://example.com/?a=1&amp;section=2>"] {
    let written = with_lead(&started, &format!("<p>{link}</p>")).expect("the reply has a place");

    assert!(html_to_text(&written).starts_with("<https://example.com/?a=1&section=2>"), "{written}");
  }

  let kept = with_lead(&started, "<p>One<o:p></o:p></p>").expect("the reply has a place");

  assert!(
    kept.contains("<p>One<o:p></o:p></p>"),
    "an unknown element that is no address stays one: {kept}"
  );
}

#[test]
fn no_markup_in_a_lead_reaches_past_its_place() {
  let started = signed_reply("swallow", "<p>The question</p>");
  let (_, below) = started.split_once("<p></p></div>").expect("the reply opens with an empty place");

  let plain = [
    "<p>a</p><plaintext>rest",
    "<p>a</p><script><!--<script>",
    "<p>a</p></div></div>",
    "<p>a</p><!-- open",
    "<p>a</p><textarea>open",
    "<p>a</p><svg><style>&lt;/style>&lt;/svg>&lt;/div>&lt;/div>",
  ];
  // Each reads otherwise once it is written out: its style leaves the math it stood in and opens a comment.
  let twice_read = ["mtext", "mi", "mo", "mn", "ms"].map(|holder| {
    format!(
      "<math><{holder}><table><mglyph><style><!--</style><img title=\"--&gt;\"></table></{holder}></math><p>hi</p>"
    )
  });

  for lead in plain.into_iter().chain(twice_read.iter().map(String::as_str)) {
    let first = with_lead(&started, lead).expect("the reply has a place");
    let page = Html::parse_document(&first);
    let quote = page
      .select(&Selector::parse("blockquote").expect("a selector"))
      .next()
      .unwrap_or_else(|| panic!("{lead} swallowed the quote: {first}"));

    assert!(quote.text().any(|text| text == "The question"), "{first}");
    assert!(
      !quote
        .ancestors()
        .filter_map(ElementRef::wrap)
        .any(|one| one.attr("data-lead").is_some()),
      "{lead} took the quote into the place: {first}"
    );
    assert_eq!(
      with_lead(&first, "Second"),
      Some(format!("<div data-lead><p>Second</p></div>{below}")),
      "after {lead}"
    );
  }

  // A draft saved with such a style in its place, written out, takes the next lead as it is written.
  let saved =
    "<math><mtext><mglyph><style><!--</style><img title=\"--&gt;\"></mglyph></mtext></math><p>hi</p>";

  assert_eq!(
    with_lead(&format!("<div data-lead>{saved}</div>{below}"), "<p><b>Second</b></p>"),
    Some(format!("<div data-lead><p><b>Second</b></p></div>{below}"))
  );
}

#[test]
fn a_lead_whose_markup_ends_with_its_place_is_kept_as_it_is_written() {
  let started = signed_reply("kept", "<p>The question</p>");
  let (_, below) = started.split_once("<p></p></div>").expect("the reply opens with an empty place");

  for lead in [
    "<table><tbody><tr><td>one</td></tr></tbody></table>",
    "<ul><li>one<ol><li>two</li></ol></li></ul>",
    "<p>See <a href=\"https://example.com/?a=1&amp;b=2\">the page</a></p>",
    "<svg viewBox=\"0 0 1 1\"><title>dot</title><path d=\"M0 0\"></path></svg>",
    "<math><mi>x</mi><mo>=</mo><mn>1</mn><mtext>or so</mtext></math>",
  ] {
    assert_eq!(with_lead(&started, lead), Some(format!("<div data-lead>{lead}</div>{below}")), "{lead}");
  }
}

#[test]
fn a_place_in_the_original_is_never_taken_for_the_drafts_own() {
  let started = signed_reply("quoted", "<div data-lead=\"\"><p>The question</p></div>");
  let (_, below) = started.split_once("<p></p></div>").expect("the reply opens with an empty place");

  assert!(below.contains("The question"), "{below}");
  assert_eq!(with_lead(below, "An answer"), None, "the reply's own place is gone");
}

/// The bytes of a picture and of another, in base64.
const PICTURE: &str = "cGljdHVyZSBieXRlcw==";
const OTHER: &str = "b3RoZXIgYnl0ZXM=";

fn shown(kind: &str, content: &str) -> String {
  format!("<img src=\"data:{kind};base64,{content}\">")
}

/// The HTML body of a draft and the pictures it goes out with, read from the message built.
fn built(draft: &Draft) -> (String, Vec<Vec<u8>>) {
  let raw = build_message(draft, &[], Purpose::Send, None, 0).expect("the message is built");
  let read = MessageParser::default().parse(&raw).expect("the message reads");
  let pictures = read
    .parts
    .iter()
    .filter(|part| part.content_type().is_some_and(|kind| kind.ctype() == "image"))
    .map(|part| part.contents().to_vec())
    .collect();

  (read.body_html(0).expect("an HTML body").into_owned(), pictures)
}

#[test]
fn a_picture_shown_many_times_goes_out_once() {
  let many = shown("image/png", PICTURE).repeat(50) + &shown("image/png", OTHER);

  // A parser that refuses markup it cannot be sure of refuses the second.
  for html in [format!("<select><xmp></xmp></select>{many}"), many.clone()] {
    let mut draft = new_draft("tester@example.com", &settings());

    draft.html = html;

    let (body, pictures) = built(&draft);

    assert_eq!(pictures, [b"picture bytes".to_vec(), b"other bytes".to_vec()]);
    assert!(!body.contains("data:"), "{body}");
    assert_eq!(body.matches("src=\"cid:").count(), 51, "{body}");
  }
}

#[test]
fn a_picture_is_named_by_an_id_of_two_sides_and_an_id_of_one_side_still_opens_and_goes_out() {
  let mut old = new_draft("tester@example.com", &settings());

  old.html = "<img src=\"cid:one-side\">".to_owned();
  old.pictures = vec![picture("one-side", b"picture bytes")];

  let saved = build_message(&old, &[], Purpose::Draft, None, 0).expect("the draft is built");
  let saved = String::from_utf8(saved).expect("the draft is text");
  let read = MessageParser::default().parse(&saved).expect("the draft reads");
  let given = read
    .parts
    .iter()
    .find_map(|part| part.content_id())
    .expect("the picture's part has an id");
  let (left, right) = given.split_once('@').expect("the id has two sides");

  assert!(!left.is_empty() && right == "inline.invalid", "{given}");

  // The same draft as a version naming a picture by the left side alone saved it.
  let saved = saved.replace(given, left);
  let at = MailRef {
    folder: "Drafts".to_owned(),
    uid: 1,
  };
  let opened =
    draft_of(saved.as_bytes(), &read_back(saved.as_bytes()), &at).expect("the saved draft opens");
  let (body, pictures) = built(&opened);

  assert_eq!(pictures, [b"picture bytes".to_vec()]);
  assert_eq!(body, format!("<img src=\"cid:{given}\">"));
}

#[test]
fn a_quote_leaves_out_only_the_pictures_past_its_limit_and_says_so_above_it() {
  let english = [("BMO_MAIL_WORDING__LANGUAGE", "en".to_owned())];
  let wording =
    Wording::load(&support::settings(&scratch("drafts", "limit"), &english)).expect("the words load");
  let held = [picture("first", b"1234"), picture("big", &[7; 100]), picture("last", b"567890")];
  let quoted = || {
    let mut original = read_back(b"");

    original.html = Some(
      "<img src=\"cid:first\"><img src=\"cid:big\"><img src=\"cid:big\"><img src=\"cid:last\">".to_owned(),
    );

    Quoted::of(original, &held, 10)
  };
  let notice = "<p>Pictures left out of the quoted message: 1 (0.1 MB). A quote carries at most 0.1 MB of \
                pictures.</p>";

  for (draft, quote) in [
    (reply_draft(&quoted(), "tester@example.com", false, &settings(), &wording), "<p>On "),
    (forward_draft(&quoted(), "tester@example.com", &settings(), &wording), "<div>-----"),
  ] {
    let carried: Vec<&[u8]> = draft.pictures.iter().map(|one| one.content.as_slice()).collect();

    assert_eq!(carried, [b"1234".as_slice(), b"567890"], "a small picture after the big one still goes");
    assert!(
      draft.html.contains(&format!("<div data-lead><p></p></div>{notice}{quote}")),
      "{}",
      draft.html
    );
  }

  let whole = Quoted::of(read_back(b""), &held, 10);

  assert!(
    !reply_draft(&whole, "tester@example.com", false, &settings(), &wording)
      .html
      .contains("left out")
  );
}

#[tokio::test]
async fn a_quote_that_left_a_picture_out_goes_only_where_the_picture_is_accepted() {
  let wording =
    Wording::load(&support::settings(&scratch("drafts", "accepted"), &[])).expect("the words load");
  let mut original = read_back(b"");

  original.html = Some("<img src=\"cid:big\">".to_owned());

  let quoted = Quoted::of(original, &[picture("big", &[7; 100])], 10);
  let mut draft = reply_draft(&quoted, "tester@example.com", false, &settings(), &wording);

  draft.to = unsigned().to;

  let sending = |missing_pictures: Vec<String>| {
    let agreed = Agreed {
      missing_pictures,
      ..Agreed::default()
    };
    let draft = &draft;

    async move { outgoing(&NoParts, Path::new("."), None, draft, &agreed).await }
  };
  let refused = sending(Vec::new()).await.err().expect("the left out picture is not accepted");

  assert_eq!(refusal(refused).0, "missing-pictures");
  assert!(sending(member("tester", &draft).missing_pictures).await.is_ok());
}

#[test]
fn a_picture_the_body_spells_out_where_no_src_shows_it_is_listed_by_its_size() {
  let mut draft = new_draft("tester@example.com", &settings());

  draft.html = format!(
    "<p style=\"background:url(data:image/png;base64,{PICTURE})\">a</p><!-- <img src=\"DATA:image/gif;BASE64,{OTHER}\"> -->\
     <p background=\"data:image/svg+xml,%3Csvg/%3E\">b</p>"
  );

  let listed: Vec<_> = member("tester", &draft)
    .pictures
    .into_iter()
    .map(|one| (one.content_id, one.name, one.media_type, one.size))
    .collect();

  assert_eq!(
    listed,
    [
      (None, "image1.png".to_owned(), "image/png".to_owned(), 13),
      (None, "image2.gif".to_owned(), "image/gif".to_owned(), 11),
      (None, "image3.svg".to_owned(), "image/svg+xml".to_owned(), 6),
    ]
  );
}

#[test]
fn a_mark_in_a_signature_is_no_place_and_no_mark_leaves_with_a_sent_mail() {
  let signed = MailSettings {
    signature: "<div data-lead><p>Sig</p></div>".to_owned(),
    ..settings()
  };
  let mut draft = new_draft("tester@example.com", &signed);

  assert!(draft.html.contains("<p>Sig</p>"), "{}", draft.html);
  assert_eq!(with_lead(&draft.html, "An answer"), None, "a new message has no place");

  draft.html = "<div data-lead><p>An answer</p></div>".to_owned();

  for (purpose, marked) in [(Purpose::Draft, true), (Purpose::Send, false), (Purpose::SentCopy, false)] {
    let raw = build_message(&draft, &[], purpose, None, 0).expect("the message is built");
    let read = MessageParser::default().parse(&raw).expect("the message reads");
    let html = read.body_html(0).expect("an HTML body");

    assert!(html.contains("<p>An answer</p>"), "{html}");
    assert_eq!(html.contains("data-lead"), marked, "{purpose:?}: {html}");
  }
}
